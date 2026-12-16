# Native controls

Run the input gallery from the workspace root.

```sh
cargo run --locked -p silvan --example input_gallery
```

Edit the site name using the keyboard, clipboard or an IME. Open **Preview observation** to see the bound name, then press Escape to return to the button that opened the dialog. Tab and Shift+Tab move focus. The gallery uses the same event dispatcher and widget implementations as a headless application.

## Building a form

Mount an `html!` view in a `Document`. Pass `control_stylesheet()` to the default origin of `Cascade::new` and put application styles in the author origin. Construct an `InputView` with the document, its root, a `LayoutTree`, logical viewport size and text renderer. Pass it to `run_input_window` to connect Winit, the native clipboard, IME and accessibility. The [gallery source](../examples/input_gallery/main.rs) shows the complete setup.

| Element | Behavior |
| --- | --- |
| `button` | Click, tap, Enter or Space to activate. Space activates on release. |
| `input type="text"`, `textarea` | Grapheme-aware movement and deletion, Shift selection, pointer placement and drag selection, select all, cut, copy and paste. Textareas support hard line breaks and vertical caret movement. |
| `input type="password"` | Single-line editing with one bullet per grapheme. Selection, deletion, paste and IME work as in a text field. Copy and cut are disabled. |
| `input type="checkbox"` | Click the control or its label, or press Space to toggle. |
| `input type="radio"` | Radios with the same nonempty name and form owner are mutually exclusive. Tab enters the group once. Arrow keys move focus and select. |
| `input type="range"` | Drag the thumb, tap the track, use arrows to step, or Home and End for the endpoints. The range reads `min`, `max`, `step` and `value`. |
| `select`, `option` | Choose with the pointer or arrow keys. Enter or Space opens the popup and confirms a highlighted option. Escape dismisses it. Each option can supply a separate stored value. |
| `dialog` | Use `command="show-modal" commandfor="id"` on the opener and `command="close"` on a dialog button. A modal paints above the document, traps Tab, blocks background interaction and restores focus on close. Applications can also call `show_modal` and `close_modal`. |

Associate a label through `<label for="...">` and a matching control ID, wrap the control in a label, or provide an accessible name with `aria-label`. Set boolean attributes by presence, for example `disabled=""`. Disabled controls skip focus and activation. Read-only fields permit selection and copying, except that passwords still block copying. A negative `tabindex` allows explicit focus and skips sequential traversal. Positive values precede ordinary DOM-order stops.

### Opt-in validated editors

Attach a `ValidatedInput` to a single `<input/>` view. Use a separate controller for each field. The controller owns the input type, value, bounds, step and invalid state. Leave those attributes out of the template. Labels, event handlers, `disabled` and `readonly` work as usual. No additional Cargo feature is required.

```rust
use silvan::{ValidatedInput, View, html};

fn dimension(width: &ValidatedInput) -> silvan::Result<View> {
    let input = html! { <input id="width"/> }.with_validation(width)?;
    let message = width.clone();
    Ok(html! {
        <section>
            <label for="width">"Width (mm)"</label>
            child { input }
            <p>{move || message.error().unwrap_or_default()}</p>
        </section>
    })
}

fn main() -> silvan::Result<()> {
    let width = ValidatedInput::number(12.5, Some(0.25), Some(50.), 0.25)?;
    let panel = dimension(&width)?;
    let day = ValidatedInput::date("2024-02-29", Some("2024-02-01"), None)?;
    let due = html! { <input aria-label="Due date"/> }.with_validation(&day)?;
    let mut document = silvan::Document::new();
    document.mount(html! { <main>child { panel } child { due }</main> });
    assert_eq!(width.number_value(), Some(12.5));
    assert_eq!(day.value(), "2024-02-29");
    Ok(())
}
```

The numeric editor accepts finite Rust `f64` values with a decimal point and optional exponent. The step must be finite and positive. Steps start at the minimum, or at zero when the minimum is absent. Up and Down commit a single step from a valid draft and stop at the bounds. The date editor checks exact `YYYY-MM-DD` Gregorian dates from year 0001 through 9999, including leap days. Both editors accept optional inclusive bounds and reject invalid initial settings. Dates use typed text without a graphical picker.

| Interaction | Result |
| --- | --- |
| Type, paste, undo or redo | `draft()` and the input's `value` attribute track the editable text. `input` carries the draft. A new edit clears a previous error. |
| Enter or leave the field | A valid draft updates `value()` and sends `change` once if the committed text changed. A failed commit preserves the draft and the previous value. The standard stylesheet marks the border and `aria-invalid` becomes true. Bind `error()` to show the reason. |
| Escape | Restore the last committed text. During IME composition the first Escape cancels only preedit. IME commit inserts text into the draft. |
| Apply a form | Call `commit()` for each field, check any relationships and then update application data. Use `set_value()` to load a saved value into both draft and committed state. These controller calls send no input events. |

The controller is retained independently of its view. Clones share state. Remounting restores the draft and error, while selection and undo history belong to the mounted text editor. The [Gantt example](collections.md#gantt-starter) keeps one controller per endpoint and checks the task's date order on Apply.

With accessibility enabled, the numeric field exposes a `SpinButton` with the committed numeric value, bounds and step. A date exposes `DateInput`. Both expose the current text, selection, validation error and ordinary text actions. `SetValue` attempts a commit. `ReplaceSelectedText` edits the draft. Editable numbers also support `Increment` and `Decrement`.

### Validating text drafts

Declaring any of the following types alone selects the single-line text editor. They support selection, clipboard, undo, IME and `maxlength`. AccessKit exposes an enabled editable field as `TextInput` with `Focus`, `ScrollIntoView`, `SetTextSelection`, `SetValue` and `ReplaceSelectedText`. Read-only fields keep the first three actions.

| Input types | What the application supplies |
| --- | --- |
| `date`, `datetime-local`, `month`, `week`, `time` | Calendar and time parsing, range checks and any picker |
| `number` | Parsing, finite values, bounds and steps. For a bounded slider use `range`. |
| `email`, `tel`, `url`, `search` | Format checks and search commands |
| `file`, `color` | A [file dialog](#window-owned-file-selection) or a color chooser |
| `image`, `reset`, `submit` | Explicit button actions for these operations |

Keep the draft from `on:input` separate from the saved value. For example, a booking app can offer a list of available days and require a positive seat count. Call this function on **Apply** and display any error beside the fields. Both `2026-02-31` and `abc` remain editable after rejection.

```rust
fn apply_booking(
    day: &str,
    seats: &str,
    available_days: &[&str],
    booking: &mut (String, u32),
) -> Result<(), &'static str> {
    if !available_days.contains(&day) {
        return Err("Choose an available day");
    }
    let count = seats.parse::<u32>().ok().filter(|&n| n > 0)
        .ok_or("Enter a positive seat count")?;
    *booking = (day.to_owned(), count);
    Ok(())
}
```

Use the [keyed tree](collections.md#keyed-trees) for keyboard navigation and accessible hierarchy, expansion and selection. A plain `div` with `role="tree"` or `role="treeitem"` remains a `GenericContainer`. A drawing is one `Canvas` node. On these elements `tabindex="0"` enables focus and scroll-into-view actions. Provide keyboard controls and expose selectable objects through labelled controls alongside the drawing. See the [role and action matrix](web-standards-support.md#fallbacks-and-accessibility).

### Boolean bindings and live state

Both template formats accept ASCII case variants of `type`, `disabled`, `readonly`, `checked`, `selected` and `maxlength`. Read these attribute names in lowercase. The compiler rejects conflicting declarations such as `type="text" TYPE="password"`. Use `readonly` or `readOnly` instead of `read-only`.

Input type values are also ASCII case-insensitive. For example, `<input TYPE="PASSWORD"/>` uses the same protection as `<input type="password"/>`. Attribute reads keep the original value spelling. Changing only its case preserves live checkedness. An unknown literal input type produces a compile error. An unknown bound type produces an error when the view is created or refreshed. Omit `type` or use `text` for an ordinary text editor. Recognized types without native behavior, such as `number`, still use the text editor.

In `html!` and `html_file!`, bind a Rust `bool` to the entire `disabled`, `readonly`, `checked` or `selected` attribute. True adds an empty attribute and false removes it. Quoted literals and Rust strings always supply a value, so `disabled="false"` and `disabled={"false"}` both disable a button. Other bindings keep their text representation, including `aria-disabled={false}` and `data-active={false}`.

Disabled controls lose focus and pointer capture. A disabled fieldset exempts controls in its first legend. A field that becomes read-only keeps focus and cancels any pending IME composition.

```rust
use silvan::{Document, html, signal};

let saved = signal(false);
let read = saved.clone();
let write = saved.clone();
let mut doc = Document::new();
let check = doc.mount(html! {
    <input type="checkbox" checked={move || read.get()} disabled={false}
        on:input={move |e| write.set(e.value() == Some("true"))}/>
});
assert!(!doc.is_checked(check));
saved.set(true);
doc.flush();
assert!(doc.is_checked(check));
```

**Migrating from attribute reads.** With an `InputView` called `view`, use these expressions after handling input or calling `view.refresh()?`.

| Question | Read |
| --- | --- |
| Is the checkbox or radio on now? | `view.document.is_checked(check)` |
| Is this option the current choice? | `view.document.is_selected(option)` |
| Which option is active, even if two have the same value? | `view.document.selected_option(select)` |
| What value would the select report? | `view.document.selected_value(select)` |
| Was the checkbox declared checked? | `view.document.node(check).unwrap().attribute("checked").is_some()` |

Activation changes live state. CSS `:checked`, painting, focus traversal and AccessKit all read that state. Attribute reads and selectors such as `[checked]`, `[selected]` and `select[value]` keep reflecting the template and its bindings. To mirror edits back to Rust, update a signal in `on:input` as above. A user change sends one `input` followed by one `change` on the activated checkbox, newly checked radio or select. Selecting the current item again and applying binding updates send neither event.

A refresh that computes the same attribute value preserves the user's edit. A changed `checked` binding sets the live state again. Checking a named radio clears its peers in the same form, including disabled peers. When a batch checks multiple peers, the last newly checked radio in document order wins.

A single select starts with a matching `select[value]`, then the first declared `selected` option, then the first enabled option. A `selected` binding that changes to true selects that option. Removing the current selection's declaration, changing the select's bound value or removing the chosen option restores the same fallback order.

An open popup follows the current selection until the user moves the highlight. Enter confirms the highlight and Escape dismisses it. A user choice follows its node across keyed reorders. The reported value comes from the option's `value` attribute or its text.

### Password fields

```rust
let field = html! { <input type="password" aria-label="Password"/> };
```

Silvan masks the displayed string before shaping, including temporary IME text. AccessKit receives a `PasswordInput` with the masked committed value and masked text runs. The source selection stays in UTF-8 byte offsets. For instance, deleting a single bullet can remove an entire emoji sequence. The desktop host requests password input from the IME where supported. The operating system controls its own candidate window.

Changing a field to `type="text"` deliberately reveals its committed value. A change between text and password cancels preedit and preserves the selection when the value is unchanged. Switching to password also cancels a pending copy or cut from that field.

**Masking provides display privacy only.** The application can read the original value through `InputView::editor(id)`, the document and input events. Keep secrets out of labels, placeholders, previews and logs. Try the synthetic **Demo password** in the input gallery.

### Undo and redo

Editable text fields and textareas keep independent histories. Use Ctrl+Z to undo and Ctrl+Y or Ctrl+Shift+Z to redo on Windows and Linux. On macOS use Command+Z and Shift+Command+Z. Adjacent typing forms one edit. Moving the selection, changing focus or calling `view.end_typing(id)` ends the group. Paste, successful cut, deletion and each IME commit are individual edits.

Use `view.undo(id)?` or `view.redo(id)?` for application commands. They return whether an edit was accepted. Query `view.editor(id)` for `can_undo()` and `can_redo()`. Undo restores the original anchor and caret, including reversed selections. Redo restores the resulting caret. Both follow the normal `beforeinput` and `input` path. Canceling an edit or composing without a commit preserves redo. An accepted change starts a new branch.

Undo and redo can restore a previous value longer than the current `maxlength`. This lets users undo a deletion from a longer initial value or replay an edit made before a limit changed. Applications can still cancel either command through `beforeinput`. New edits must fit the current limit or shorten an over-limit value.

History stores changed UTF-8 ranges and selection endpoints under a 1 MiB budget per editor. Oldest edits expire first. A single change larger than the budget applies and clears the history. Password fields never record edits. Mirroring the same text through a signal retains history. Replacing the value externally, switching password protection and unmounting reset it. Call `view.clear_history(id)` on a successful file load, even if the new file contains identical text.

## Events and values

See the [event vocabulary and listener lifetime](v0.5.0.md#input-and-event-names) for typed registrations, custom events and removal.

Bind callbacks with `on:input`, `on:change`, `on:beforeinput`, `on:focus`, `on:blur`, `on:keydown`, `on:keyup`, pointer and composition events, and dialog `on:cancel` and `on:close`. The existing `on:click` API takes a `ClickEvent`. Use `Document::listen` for capture listeners or a cancelable click handler. Events travel down the ancestor path in capture order and back up through bubbling. Call `stop_propagation()` to stop delivery to further nodes and `prevent_default()` to veto a default action.

```rust
use silvan::{html, signal};

let name = signal(String::new());
let preview = name.clone();
let form = html! {
    <main>
        <label for="name">"Name"</label>
        <input id="name" maxlength="80"
            on:beforeinput={|event| {
                if event.value().is_some_and(|s| s.contains('\t')) {
                    event.prevent_default();
                }
            }}
            on:input={move |event| name.set(event.value().unwrap_or_default().to_owned())}/>
        <p>{move || preview.get()}</p>
    </main>
};
```

A text field's `beforeinput` carries the proposed complete value. Rejecting it preserves the committed value and selection. `maxlength` counts UTF-16 code units. The `input` event carries the new string, selected option value, slider value, or checkbox/radio state as `"true"` or `"false"`. A changed text field emits `change` on blur. Slider drags emit `input` while moving and `change` on release. Signal writes flush before the next paint. After application code mounts, unmounts or updates bindings directly, call `InputView::refresh` before reading geometry or submitting an input event.

## Platform integration

### Desktop frame pacing and input

Each desktop window presents with FIFO VSync. Silvan schedules redraws for dirty windows using the refresh rate reported by the current monitor. A monitor move triggers a new rate check. When the rate is unknown the window relies on FIFO alone. The scheduler sleeps while idle, skips hidden or zero-sized windows and samples active transitions at redraw time. Native expose requests can still repaint a window.

The UI thread dispatches keys, buttons, IME, touch and wheel events in order as they arrive. All wheel deltas contribute to scrolling, including changes of direction and movement passed to a parent. Silvan builds the resulting display list once at redraw. Input and drawing share the UI thread, so slow callbacks or GPU waits can still delay delivery.

For unmodified vertical wheel input over a virtual table, the desktop host accumulates an offset and updates the body once per redraw. A line wheel moves 36 logical pixels per line over 100 ms. Pixel deltas and reduced motion go directly to the requested position on the next redraw. The host clamps each delta in order, including reversals at the ends of the table. Button and key events settle pending scrolling before dispatch.

This applies when the body is the only vertical scroll target. Wheel listeners on the dispatch path, nested scrolling, transformed axes, popups and captured gestures retain ordinary event handling. Direct `InputView::handle` calls continue to apply scrolling synchronously.

Consecutive resizes, mouse drags on scrollbars and unobserved range slider drags use the latest sample before a redraw or the next ordered event. A slider with an `input` or `pointermove` listener on its dispatch path keeps every move. [Custom elements](collections.md) can opt in when the final pointer position determines the result. The Gantt example does this for task bars. Leave it off for freehand drawing.

During an eligible drag, the host remembers a cursor exit with the pending position. Releasing after that exit without a new position cancels the drag. A new position supersedes the exit. Direct calls to `InputView::handle` and raw `SceneEvent` callbacks continue to receive every event.

The default is `FrameLatency::Two`. To request a shorter GPU queue for one window, use the builder before `run` or inside the configuration closure of `Windows::open`.

```rust
use silvan::{App, FrameLatency};

let app = App::new().frame_latency(FrameLatency::One);
```

Windows inherit the builder setting and retain their own choice across surface and device recovery. A driver can clamp the requested depth. One frame in flight can reduce queuing but may stall the UI thread during acquisition. Compare the [native timing probe](../benchmarks/README.md#desktop-frame-pacing) on the target hardware.

### Commands and shortcuts

Use one `Commands` registry per window. Register an action once, pass the same registry to the command widgets and call `view.set_commands(commands.clone())?` after mounting or during `InputWindowEvent::Opened`. The [command studio](../examples/commands/main.rs) connects every route to the same drawing state.

```rust
use silvan::{Command, CommandError, CommandId, CommandScope, Commands};

fn install_grid(commands: &Commands) -> Result<(), CommandError> {
    let grid = CommandId(1);
    let mut entry = Command::new(grid, "Show grid", CommandScope::Document)
        .with_shortcut("Primary+G".parse()?);
    entry.description = "Toggle construction lines".into();
    entry.checked = Some(false);
    commands.register(entry, move |view| {
        let commands = view.commands();
        let visible = commands.get(grid).unwrap().checked != Some(true);
        commands.set_checked(grid, Some(visible)).unwrap();
        commands.set_status(if visible { "Grid visible" } else { "Grid hidden" });
    })
}
```

Clones share registrations. Call `remove(id)` to retire an action. The last registry handle releases the remaining handlers. Use `view.commands()` inside a handler to avoid retaining its own registry. A handler can remove itself during dispatch. Checked state belongs to the application, so all controls can reflect the same model change after a successful edit.

Use `view.invoke_command(id)` for a programmatic action. Its `CommandResult` distinguishes invocation, missing registration, disabled state, hidden state and inactive scope. Follow direct edits with `view.try_refresh()?`. Input dispatch refreshes automatically. The last routing result is available through `view.last_command()`. For a custom button set `data-command` to the numeric ID. The default click action runs the handler after listeners unless a listener prevents the default. Avoid wiring a second invocation to that click.

Bindings are space-separated strokes such as `Primary+K F`. Primary means Command on macOS and Ctrl elsewhere. Ctrl, Meta (Command), Alt and Shift are distinct. Use `Space` and `Plus` for literal keys. A physical stroke such as `Alt+@KeyY` takes precedence over the logical character in the same scope when the host provides a physical key. Winit sends `InputEvent::Keyboard`. Listeners can read `key_modifiers()` and `physical_key()`. Synthetic hosts can still use `InputEvent::Key` with the platform shortcut flag.

- Active composition and AltGr text suppress accelerators. Text entry, selection, clipboard, undo and redo stay in the editor. Capture cancellation, pending chord cancellation and popup dismissal take precedence over ordinary Escape bindings.
- A modal accepts only `CommandScope::Modal(dialog_id)` commands. Otherwise resolution checks the active tool, the active document, then the application. Documents start active and tools inactive. Use `set_document_active` and `set_tool_active` as the context changes. A matched disabled or hidden binding blocks fallback to the same key in a lower scope.
- Registration checks both the current map and the map used by restore. A duplicate ID, a same-scope collision or a complete shortcut that prefixes another is rejected. Chords can share incomplete prefixes. `remap(id, Some(shortcut))` checks before replacing the old binding. `None` unbinds it. `restore_defaults()` restores registered accelerators. Save overrides in application preferences if they should survive restart.
- Each view owns its pending chord. An unmatched suffix, Escape, a focus or registry change, blur or closing the window cancels it. Repeats never invoke commands. The one-second interval between strokes is configurable with `set_chord_timeout`. Expiry is checked on query or input, without scheduling idle frames.

### Menus and anchored popups

A button with `command="show-popover"` and `commandfor="file-menu"` opens the element with that ID and a `popover` attribute. Use a named `<menu popover="" aria-label="File">` with `<button role="menuitem">` children for commands. Use a `<div popover="">` for a panel with ordinary controls. An application can also call `view.show_popup(opener, panel)` and `view.close_popup()`.

The popup is positioned in logical pixels at the visible opener. It can open above the opener and shift inside the viewport. Pointer hit testing and accessibility use its displayed bounds. Opening moves focus into the panel. In a menu, Up and Down cycle through enabled commands and Home and End jump to the first and last. Enter or Space activates one command. Escape restores the opener. Tab leaves a menu or moves between controls in a general popup. An outside press dismisses the panel. A menu item can use `disabled` or a reactive `aria-disabled="true"`. AccessKit exposes the menu name, focused item, disabled state and opener's expansion state.

Use `command_menu` with `MenuItem::Command` and `MenuItem::Submenu`. Mount panels as siblings with unique IDs. Right opens the selected submenu. Left or Escape closes one level. Activation closes the stack. If the original opener disappears or becomes ineligible, focus goes to the first tabbable control outside the stack, then the active modal, otherwise no control. Set `data-context-menu="file-menu"` on a focusable element for secondary-click, Shift+F10 and the context-menu key. A host can position the panel explicitly with `show_popup_at`.

`command_palette` searches labels and descriptions case-insensitively. Hidden entries are omitted. Each page mounts at most eight results. From search, use Down or Up to reach the first or last enabled match, Enter to invoke the first enabled match, and Tab to reach paging buttons. The mounted palette retains its query between openings.

`command_toolbar` takes a `Toolbar` and an overflow panel ID. Set its visible button count with `set_capacity`, for example when a panel resizes. Remaining commands appear under **More**. Alt+Left and Alt+Right move buttons within the visible row. Use `move_button` with a zero-based position to move entries across the overflow boundary. `Toolbar::restore_defaults` resets order and capacity. Hover or focus shows the command description and current shortcut. Successful invocations post the label to a status line unless the handler supplies more specific feedback. AccessKit exposes focus, disabled and checked states, labels, shortcuts, tooltips and status updates.

### Deferring a window close

The title bar and `handle.request_close()?` take the same path. By default either closes that window immediately. For [runtime documents](v0.5.0.md#runtime-windows), use `windows.opener().with_close_handler(|| Message::CloseRequested)`. For a preconfigured window, register the handler before running the event loop.

```rust
windows.on_close_requested(&editor, || Message::CloseRequested)?;
```

Handle `InputWindowEvent::Message(Message::CloseRequested)` on the UI thread. Return `WindowAction::Close` to accept, `Keep` to cancel or `Refresh` after opening a confirmation dialog. While the window stays open, further requests can arrive. Reuse the active confirmation. After approval, return `Close` or queue `handle.complete_close()?`. The existing boolean `handle.close()` shortcut also bypasses the handler. Each picker belongs to its window. A second request there produces `FileRejected` with `PickerBusy`. Retiring the owner discards late picker replies. Other windows retain their own behavior. See the [editor and preview](../examples/editor_preview/main.rs).

### Recovering from a failed save

An `Err` from a `Windows::open` handler ends the shared event loop. `Windows::run` returns that error, even if another window was still open. Reserve this path for failures that prevent the application from continuing. Use `Ok(WindowAction::Close)` to retire only the addressed window.

In the [editor](../examples/editor_preview/main.rs), the file worker sends the result back as a message. [`Note::finish`](../examples/editor_preview/files.rs) clears the pending operation and takes the deferred close request. On failure it puts the path and error into the status signal, leaves the saved revision alone and returns a task that restores focus. The handler returns `Ok(WindowAction::Refresh)`, so the user can correct the problem and retry while the preview stays open.

A successful retry saves the revision captured when the worker started. If a newer edit arrived, that revision becomes the saved baseline and the current draft stays open. The **Unsaved** indicator compares their contents. Only a successful save of the still-current revision can resume the deferred close.

### Window-owned file selection

Call `handle.pick_file(FileDialog::Open, None)` to open a picker. Use `FileDialog::Save` or `FileDialog::SaveAs` for a destination and pass an optional suggested path. The host allows one outstanding picker per window. A worker waits for completion while the event loop continues serving the other windows. The originating window receives `InputWindowEvent::File(FileSelection { dialog, path })`. A single-file drop delivers the same Open event. A dismissed picker supplies `None`. Closing the owner retires its address and discards subsequent completions.

Windows, macOS and X11 deliver native drops through Winit. On Wayland, use the Open picker. Winit 0.30 does not deliver file-drop events on that backend.

The editor uses the current path for Save and asks for a destination for the first Save or any Save As. Its file worker reads UTF-8, retains the first line-ending convention and stages writes in the destination directory. A successful read or write updates the active path. Errors appear in the editor with the affected path. A dirty draft requires a decision before closing, opening or accepting a file drop. A save resumes that action only if the saved revision is still current. Canceling the picker or encountering a file error leaves the draft intact. [Editor file commands](../examples/editor_preview/files.rs)

### IME and accessibility

Pointer coordinates and the caret rectangle use logical pixels. The Winit host translates mouse, touch and wheel positions with the window scale, supplies logical keys and committed text, and sends the visible caret rectangle to the platform IME. Preedit text is temporary and underlined. A commit replaces the selection once. Canceling composition restores the committed text. The keyboard shortcut modifier is Command on macOS and Control on Windows and Linux.

A custom host can feed `InputEvent` to `InputView::handle` and repaint when it returns `true`. For a copy or cut, write `pending_clipboard_text()` to the clipboard and acknowledge the result with `finish_clipboard_write(success)`. A failed transfer preserves the selection.

The default `accessibility` feature connects an AccessKit adapter to each input window. The semantic tree carries roles, names, focus, checked and expanded states, numeric limits, disabled/read-only state, text runs and selection. Screen-reader actions use the same control behavior as keyboard and pointer input. The portable tree is available through `accessibility_tree(scale)` with physical window bounds.

Try the [input gallery](../examples/README.md#input-gallery) to explore focus, selection and composition. Focus **Site name**, start an IME composition and cancel or commit the text. Open the modal and close it with Escape to return focus to the opener.
