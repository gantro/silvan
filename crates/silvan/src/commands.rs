use crate::{Command, CommandId, Commands, EventData, Signal, View, html, signal};

/// A command or an opener for a sibling menu identified by its DOM id.
#[derive(Clone)]
pub enum MenuItem {
    Command(CommandId),
    Submenu { label: String, panel: String },
}

fn tooltip(c: &Command) -> String {
    let mut text = if c.description.is_empty() {
        &c.label
    } else {
        &c.description
    }
    .clone();
    if let Some(keys) = &c.shortcut {
        text.push_str(&format!(" ({keys})"));
    }
    text
}

fn action(commands: &Commands, id: CommandId, toolbar: Option<&Toolbar>) -> View {
    let [name, caption, check, role, title, keys, disabled, ordering] =
        std::array::from_fn(|_| commands.clone());
    let button = toolbar.is_some();
    let [hover, focus, blur, reorder] = std::array::from_fn(|_| toolbar.cloned());
    html! {
        <button data-command={id.0}
            role={move || if button { "button" }
                else if role.get(id).is_some_and(|c|c.checked.is_some()) { "menuitemcheckbox" }
                else { "menuitem" }}
            aria-label={move || name.get(id).map(|c| c.label).unwrap_or_default()}
            title={move || title.get(id).map(|c|tooltip(&c)).unwrap_or_default()}
            aria-keyshortcuts={move || keys.get(id).and_then(|c|c.shortcut).map(|s|s.to_string()).unwrap_or_default()}
            aria-checked={move || match check.get(id).and_then(|c|c.checked) {
                Some(true) => "true", Some(false) => "false", None => ""
            }}
            disabled={move || !disabled.is_enabled(id)}
            on:pointermove={move |_| if let Some(t)=&hover { t.hint.set(Some(id)) }}
            on:focus={move |_| if let Some(t)=&focus { t.hint.set(Some(id)) }}
            on:blur={move |_| if let Some(t)=&blur { t.hint.set(None) }}
            on:keydown={move |e| {
                if let Some(t)=&reorder && let EventData::Key { key, modifiers, .. }=&e.data
                    && modifiers.alt && !modifiers.shortcut && matches!(key.as_str(),"ArrowLeft"|"ArrowRight") {
                    t.shift(&ordering, id, key=="ArrowRight");
                    e.prevent_default();
                }
            }}>
            {move || caption.get(id).map(|c|{
                let mut text = match c.checked {
                    Some(true) => format!("[x] {}",c.label),
                    Some(false) => format!("[ ] {}",c.label),
                    None => c.label,
                };
                if !button && let Some(s)=c.shortcut { text.push_str(&format!("   {s}")); }
                text
            }).unwrap_or_default()}
        </button>
    }
}

/// Mount once as a sibling of its opener, including for context menus.
pub fn command_menu(
    id: impl Into<String>,
    label: impl Into<String>,
    commands: &Commands,
    items: Vec<MenuItem>,
) -> View {
    let (id, label) = (id.into(), label.into());
    let [filter, actions] = std::array::from_fn(|_| commands.clone());
    let entries = items.clone();
    html! {
        <menu popover="" id={id} aria-label={label} class="command-menu">
            for index in entries.iter().enumerate().filter_map(|(i,item)| match item {
                MenuItem::Command(id) if !filter.get(*id).is_some_and(|c|!c.hidden) => None,
                _ => Some(i),
            }).collect::<Vec<_>>() {
                match items[index].clone() {
                    MenuItem::Command(id) => action(&actions, id, None),
                    MenuItem::Submenu{label,panel} => {
                        let caption=format!("{label}  ›");
                        html! {
                        <button role="menuitem" command="show-popover" commandfor={panel}
                            aria-label={label}>{caption}</button>
                        }
                    },
                }
            }
        </menu>
    }
}

/// Toolbar configuration. Capacity counts commands, excluding the overflow opener.
#[derive(Clone)]
pub struct Toolbar {
    defaults: Vec<CommandId>,
    capacity: usize,
    order: Signal<Vec<CommandId>>,
    slots: Signal<usize>,
    hint: Signal<Option<CommandId>>,
}
impl Toolbar {
    /// Ignore duplicate ids while preserving the first occurrence.
    pub fn new(mut ids: Vec<CommandId>, capacity: usize) -> Self {
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));
        Self {
            order: signal(ids.clone()),
            defaults: ids,
            capacity,
            slots: signal(capacity),
            hint: signal(None),
        }
    }
    pub fn order(&self) -> Vec<CommandId> {
        self.order.get()
    }
    pub fn set_capacity(&self, capacity: usize) {
        self.slots.set(capacity);
    }
    pub fn move_button(&self, id: CommandId, position: usize) -> bool {
        let mut ids = self.order();
        let Some(old) = ids.iter().position(|i| *i == id) else {
            return false;
        };
        if position >= ids.len() || old == position {
            return false;
        }
        ids.remove(old);
        ids.insert(position, id);
        self.order.set(ids);
        true
    }
    fn shift(&self, commands: &Commands, id: CommandId, forward: bool) {
        // Keep the focused control mounted. Skip hidden or removed entries.
        let visible = self.buttons(commands, false);
        if let Some(i) = visible.iter().position(|n| *n == id)
            && let Some(neighbor) = visible.get(if forward { i + 1 } else { i.saturating_sub(1) })
            && let Some(index) = self.order().iter().position(|n| n == neighbor)
        {
            self.move_button(id, index);
        }
    }
    pub fn restore_defaults(&self) {
        self.order.set(self.defaults.clone());
        self.set_capacity(self.capacity);
        self.hint.set(None);
    }
    fn buttons(&self, commands: &Commands, overflow: bool) -> Vec<CommandId> {
        let visible: Vec<_> = self
            .order()
            .into_iter()
            .filter(|id| commands.get(*id).is_some_and(|c| !c.hidden))
            .collect();
        let split = self.slots.get().min(visible.len());
        if overflow {
            visible[split..].to_vec()
        } else {
            visible[..split].to_vec()
        }
    }
}

/// Mount a toolbar, overflow menu, contextual tooltip and status line.
/// Alt+Left/Right moves a focused button in the configured order.
pub fn command_toolbar(
    commands: &Commands,
    toolbar: &Toolbar,
    overflow_id: impl Into<String>,
) -> View {
    let panel = overflow_id.into();
    let opener = panel.clone();
    let [
        visible,
        buttons,
        extra,
        overflow,
        overflow_actions,
        tips,
        status,
    ] = std::array::from_fn(|_| commands.clone());
    let [bar, controller, more, menu, tip] = std::array::from_fn(|_| toolbar.clone());
    html! {
        <div class="command-strip">
            <div role="toolbar" aria-label="Commands">
                for id in bar.buttons(&visible,false) { action(&buttons,id,Some(&controller)) }
                <button command="show-popover" commandfor={opener}
                    style={move || if more.buttons(&extra,true).is_empty() {"display:none"} else {""}}>
                    "More"
                </button>
            </div>
            <div role="tooltip">{move || tip.hint.get().and_then(|id|tips.get(id)).map(|c|tooltip(&c)).unwrap_or_default()}</div>
            <div role="status">{move || status.status()}</div>
            <menu popover="" id={panel} class="command-menu" aria-label="More commands">
                for id in menu.buttons(&overflow,true) { action(&overflow_actions,id,None) }
            </menu>
        </div>
    }
}

const PAGE: usize = 8;

/// Search labels and descriptions. Only one page is mounted at a time.
pub fn command_palette(id: impl Into<String>, commands: &Commands) -> View {
    let id = id.into();
    let query = signal(String::new());
    let page = signal(0usize);
    let [search, actions, count] = std::array::from_fn(|_| commands.clone());
    let [write, read, term] = std::array::from_fn(|_| query.clone());
    let [reset, current, previous, next, start, end] = std::array::from_fn(|_| page.clone());
    html! {
        <div popover="" id={id} class="command-palette" data-command-palette="" aria-label="Command palette">
            <input type="search" aria-label="Find command" placeholder="Find command"
                on:input={move |e| {reset.set(0);write.set(e.value().unwrap_or_default().to_owned());}}/>
            for id in search.search(&read.get()).into_iter().skip(current.get()*PAGE).take(PAGE).collect::<Vec<_>>() {
                action(&actions,id,None)
            }
            <button disabled={move || start.get()==0}
                on:click={move |_| previous.update(|n|*n=n.saturating_sub(1))}>"Previous"</button>
            <button disabled={move || (end.get()+1)*PAGE>=count.search(&term.get()).len()}
                on:click={move |_| next.update(|n|*n+=1)}>"Next"</button>
        </div>
    }
}
