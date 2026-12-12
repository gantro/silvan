//! Editing positions are UTF-8 offsets at extended grapheme boundaries.
use std::{borrow::Cow, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

const MASK: &str = "•";

pub fn stops(text: &str) -> impl DoubleEndedIterator<Item = usize> + '_ {
    text.grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
}

fn floor(text: &str, at: usize) -> usize {
    stops(text).take_while(|&i| i <= at).last().unwrap_or(0)
}

fn mask_offset(text: &str, byte: usize) -> usize {
    text.grapheme_indices(true)
        .take_while(|&(i, _)| i < byte)
        .count()
        * MASK.len()
}

// An IME can supply a combining mark that joins the previous grapheme.
// Highlight the entire mask for a nonempty clause, even across that join.
fn mask_range(text: &str, range: Range<usize>) -> Range<usize> {
    let end = mask_offset(text, range.end);
    if range.is_empty() {
        return end..end;
    }
    mask_offset(text, floor(text, range.start))..end
}

fn mask(text: &str) -> String {
    MASK.repeat(text.graphemes(true).count())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
}

#[derive(Debug, Clone)]
pub struct Editor {
    value: String,
    password: bool,
    anchor: usize,
    caret: usize,
    composition: Option<(String, Option<(usize, usize)>)>,
}

impl Editor {
    pub fn new(value: String) -> Self {
        let end = value.len();
        Self {
            value,
            password: false,
            anchor: end,
            caret: end,
            composition: None,
        }
    }
    /// A single-line password editor. Only the application-facing editing API
    /// sees the source text. Presentation and accessibility use mask offsets.
    pub fn password(value: String) -> Self {
        Self {
            password: true,
            ..Self::new(value)
        }
    }
    pub fn is_password(&self) -> bool {
        self.password
    }
    /// Committed text for accessibility, excluding any active IME preedit.
    pub fn display_value(&self) -> Cow<'_, str> {
        if self.password {
            Cow::Owned(mask(&self.value))
        } else {
            Cow::Borrowed(&self.value)
        }
    }
    /// Map a committed source byte boundary to the corresponding display byte.
    pub fn display_offset(&self, byte: usize) -> usize {
        if self.password {
            mask_offset(&self.value, byte)
        } else {
            byte
        }
    }
    /// Map a committed display byte boundary back to a source grapheme boundary.
    pub fn source_offset(&self, byte: usize) -> usize {
        if self.password {
            stops(&self.value)
                .nth(byte / MASK.len())
                .unwrap_or(self.value.len())
        } else {
            byte
        }
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    pub fn anchor(&self) -> usize {
        self.anchor
    }
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn selected_text(&self) -> &str {
        &self.value[self.selection()]
    }
    pub fn select(&mut self, anchor: usize, caret: usize) {
        self.cancel_preedit();
        self.anchor = floor(&self.value, anchor);
        self.caret = floor(&self.value, caret);
    }
    pub fn replace(&mut self, text: &str) {
        let selection = self.selection();
        let end = selection.start + text.len();
        self.value.replace_range(selection, text);
        self.caret = stops(&self.value)
            .find(|&i| i >= end)
            .unwrap_or(self.value.len());
        self.anchor = self.caret;
        self.cancel_preedit();
    }
    pub fn move_to(&mut self, motion: Motion, extend: bool) {
        use Motion::*;
        let range = self.selection();
        let c = self.caret;
        let start = self.value[..c].rfind('\n').map_or(0, |i| i + 1);
        let end = self.value[c..]
            .find('\n')
            .map_or(self.value.len(), |i| i + c);
        let column = self.value[start..c].graphemes(true).count();
        let at = match motion {
            Left if !extend && !range.is_empty() => range.start,
            Right if !extend && !range.is_empty() => range.end,
            Left => stops(&self.value).rev().find(|&i| i < c).unwrap_or(0),
            Right => stops(&self.value)
                .find(|&i| i > c)
                .unwrap_or(self.value.len()),
            Home => start,
            End => end,
            Up if start > 0 => {
                let line = &self.value[..start - 1];
                let offset = line.rfind('\n').map_or(0, |i| i + 1);
                offset
                    + stops(&line[offset..])
                        .nth(column)
                        .unwrap_or(line.len() - offset)
            }
            Down if end < self.value.len() => {
                let line = self.value[end + 1..].split('\n').next().unwrap();
                end + 1 + stops(line).nth(column).unwrap_or(line.len())
            }
            Up => 0,
            Down => self.value.len(),
        };
        self.select(if extend { self.anchor } else { at }, at);
    }
    pub fn delete(&mut self, backwards: bool) {
        if self.selection().is_empty() {
            self.move_to(
                if backwards {
                    Motion::Left
                } else {
                    Motion::Right
                },
                true,
            );
        }
        self.replace("");
    }
    pub fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        self.composition = (!text.is_empty()).then_some((text, cursor));
    }
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }
    pub fn cancel_preedit(&mut self) {
        self.composition = None;
    }
    fn with_preedit(&self, text: &str) -> String {
        let range = self.selection();
        let mut shown = String::with_capacity(self.value.len() - range.len() + text.len());
        shown.push_str(&self.value[..range.start]);
        shown.push_str(text);
        shown.push_str(&self.value[range.end..]);
        shown
    }
    /// Selection in the displayed string, including the IME's active clause.
    pub fn visible_selection(&self) -> Range<usize> {
        match &self.composition {
            None => {
                let range = self.selection();
                self.display_offset(range.start)..self.display_offset(range.end)
            }
            Some((text, Some((a, b)))) => {
                let start = self.selection().start;
                let range = start + floor(text, *a.min(b))..start + floor(text, *a.max(b));
                if self.password {
                    mask_range(&self.with_preedit(text), range)
                } else {
                    range
                }
            }
            Some((_, None)) => 0..0,
        }
    }
    /// Display string, visible caret and marked composition range. The committed value
    /// and original selection survive preedit cancellation.
    pub fn presentation(&self) -> (String, Option<usize>, Option<Range<usize>>) {
        if let Some((text, cursor)) = &self.composition {
            let start = self.selection().start;
            let shown = self.with_preedit(text);
            let caret = cursor.map(|(_, b)| start + floor(text, b));
            let marked = start..start + text.len();
            if self.password {
                return (
                    mask(&shown),
                    caret.map(|i| mask_offset(&shown, i)),
                    Some(mask_range(&shown, marked)),
                );
            }
            (shown, caret, Some(marked))
        } else {
            (
                self.display_value().into_owned(),
                Some(self.display_offset(self.caret)),
                None,
            )
        }
    }
}
