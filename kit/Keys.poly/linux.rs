//! poly-keys for GTK4 (Linux): one keyboard router, the same rules as on macOS and Windows.
//!
//! Widgets register the keys they answer while they are mapped; each press goes to ONE command:
//! the most specific scope (overlay > card > page > section), then the latest registered; not
//! while typing in a text field (unless `in_fields`), not arrows while a list has focus, not
//! Return/Space on a focused button, only overlay commands while `set_suspended` says so.
//!
//! ```ignore
//! poly_keys::register(&list, Scope::Section, vec![
//!     KeyCommand::new("list.down", "down", "Next note", |_| store.move_by(1)).group("Move"),
//!     KeyCommand::new("list.pin", "p", "Pin", |_| store.toggle_pin()).when(|| store.has_selection()),
//! ]);
//! let root = poly_keys::with_shortcuts(&content);   // the `?` list over the page
//! poly_keys::attach(&window);                          // route this window's keys
//! ```
//!
//! Keys are written as on every platform: "down", "shift+right", "cmd+return", "esc", "1-9",
//! "?". `cmd` is the primary modifier: ⌘ on Apple platforms, Ctrl here. POLY_KEYS="down ?"
//! plays keys through the router (after poly-verify's ready in a snapshot, else after
//! POLY_KEYS_AFTER seconds, default 1.5), printing what took each one.

use gtk4 as gtk;
use gtk::{gdk, glib, prelude::*};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Scope {
    Section,
    Page,
    Card,
    Overlay,
}

/// One key press, from any source, in platform-neutral form.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct KeyPress {
    /// "left", "right", "up", "down", "return", "space", "esc", "tab", or the typed character.
    pub key: String,
    pub shift: bool,
    pub cmd: bool,
    pub alt: bool,
}

impl KeyPress {
    pub fn new(key: &str) -> KeyPress {
        KeyPress { key: key.into(), ..Default::default() }
    }

    /// A press as POLY_KEYS writes it.
    pub fn from_token(token: &str) -> Option<KeyPress> {
        let spec = KeySpec::parse(token);
        if spec.key.is_empty() || spec.key == "1-9" {
            return None;
        }
        let key = if spec.shift && spec.key.chars().count() == 1 { spec.key.to_uppercase() } else { spec.key.clone() };
        Some(KeyPress { key, shift: spec.shift || spec.key == "?", cmd: spec.cmd, alt: spec.alt })
    }

    pub fn is_arrow(&self) -> bool {
        matches!(self.key.as_str(), "left" | "right" | "up" | "down")
    }
}

/// A key as commands write it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct KeySpec {
    pub key: String,
    pub shift: bool,
    pub cmd: bool,
    pub alt: bool,
}

const NAMED: [&str; 8] = ["left", "right", "up", "down", "return", "space", "esc", "tab"];

impl KeySpec {
    pub fn parse(text: &str) -> KeySpec {
        let lower = text.to_lowercase();
        let mut parts: Vec<&str> = lower.split('+').collect();
        if text.ends_with('+') {
            parts.truncate(parts.len().saturating_sub(2));
            parts.push("+");
        }
        let key = parts.pop().unwrap_or_default().to_string();
        let mut spec = KeySpec { key, ..Default::default() };
        for m in parts {
            match m {
                "shift" => spec.shift = true,
                "cmd" | "command" | "ctrl" | "control" => spec.cmd = true,
                "alt" | "opt" | "option" => spec.alt = true,
                _ => {}
            }
        }
        spec
    }

    /// The caps to draw: ["Ctrl", "["].
    pub fn caps(&self) -> Vec<String> {
        let mut c = Vec::new();
        if self.cmd {
            c.push("Ctrl".to_string());
        }
        if self.alt {
            c.push("Alt".to_string());
        }
        if self.shift {
            c.push("Shift".to_string());
        }
        c.push(match self.key.as_str() {
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "return" => "Enter".into(),
            "space" => "Space".into(),
            "esc" => "Esc".into(),
            "tab" => "Tab".into(),
            "1-9" => "1–9".into(),
            k => k.to_uppercase(),
        });
        c
    }

    /// Whether a press is this key; for "1-9" returns the digit.
    pub fn matches(&self, p: &KeyPress) -> Option<i32> {
        if p.cmd != self.cmd || p.alt != self.alt {
            return None;
        }
        let typed = p.key.to_lowercase();
        let ok = match self.key.as_str() {
            k if NAMED.contains(&k) => typed == k && p.shift == self.shift,
            "1-9" => {
                let n: i32 = p.key.parse().ok()?;
                return (1..=9).contains(&n).then_some(n);
            }
            "?" => p.key == "?",
            "+" => p.key == "+" || p.key == "=",
            "-" => p.key == "-" || p.key == "_",
            k => typed == k && k.chars().count() == 1 && (!self.shift || p.shift),
        };
        ok.then_some(0)
    }
}

/// One key and what it does.
#[derive(Clone)]
pub struct KeyCommand {
    pub id: String,
    pub keys: String,
    pub label: String,
    pub group: String,
    pub hidden: bool,
    pub in_fields: bool,
    pub when: Rc<dyn Fn() -> bool>,
    pub run: Rc<dyn Fn(i32)>,
}

impl KeyCommand {
    pub fn new(id: &str, keys: &str, label: &str, run: impl Fn(i32) + 'static) -> KeyCommand {
        KeyCommand {
            id: id.into(),
            keys: keys.into(),
            label: label.into(),
            group: "Page".into(),
            hidden: false,
            in_fields: false,
            when: Rc::new(|| true),
            run: Rc::new(run),
        }
    }
    pub fn group(mut self, group: &str) -> Self {
        self.group = group.into();
        self
    }
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }
    pub fn in_fields(mut self) -> Self {
        self.in_fields = true;
        self
    }
    pub fn when(mut self, when: impl Fn() -> bool + 'static) -> Self {
        self.when = Rc::new(when);
        self
    }
}

/// What has focus when a key arrives.
#[derive(Clone, Copy, Default, Debug)]
pub struct Context {
    pub typing: bool,
    pub owns_arrows: bool,
    pub owns_enter: bool,
    pub suspended: bool,
}

#[derive(Clone)]
pub struct Entry {
    pub scope: Scope,
    pub order: u64,
    pub command: KeyCommand,
}

/// The command a press goes to (pure). `entries` are best first.
pub fn choose(press: &KeyPress, entries: &[Entry], context: Context) -> Option<(Entry, i32)> {
    let enter = press.key == "return" || press.key == "space";
    for entry in entries {
        let c = &entry.command;
        let Some(digit) = KeySpec::parse(&c.keys).matches(press) else { continue };
        if context.typing && !c.in_fields {
            continue;
        }
        if context.suspended && entry.scope != Scope::Overlay {
            continue;
        }
        if press.is_arrow() && context.owns_arrows {
            continue;
        }
        if enter && context.owns_enter {
            continue;
        }
        if !(c.when)() {
            continue;
        }
        return Some((entry.clone(), digit));
    }
    None
}

struct Registered {
    widget: glib::WeakRef<gtk::Widget>,
    scope: Scope,
    order: u64,
    commands: Vec<KeyCommand>,
}

type Hook = Box<dyn Fn(&KeyPress, Option<&gtk::Window>) -> bool>;

#[derive(Default)]
struct State {
    registered: Vec<Registered>,
    counter: u64,
    unhandled: Vec<Hook>,
    suspended: Option<Box<dyn Fn() -> bool>>,
    app_keys: Vec<(String, String)>,
    sheet_shown: bool,
    sheet_listeners: Vec<Box<dyn Fn(bool)>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Registers (or replaces) a widget's keys; they count while the widget is mapped.
pub fn register(widget: &impl IsA<gtk::Widget>, scope: Scope, commands: Vec<KeyCommand>) {
    let widget = widget.as_ref().clone();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.registered.retain(|r| r.widget.upgrade().is_some_and(|w| w != widget));
        s.counter += 1;
        let order = s.counter;
        s.registered.push(Registered { widget: widget.downgrade(), scope, order, commands });
    });
    start_feed();
}

/// Keys nothing took go to these, in order (poly-navigation answers Esc here).
pub fn on_unhandled(hook: impl Fn(&KeyPress, Option<&gtk::Window>) -> bool + 'static) {
    STATE.with(|s| s.borrow_mut().unhandled.push(Box::new(hook)));
}

/// While this returns true (a palette is up), only overlay commands run.
pub fn set_suspended(when: impl Fn() -> bool + 'static) {
    STATE.with(|s| s.borrow_mut().suspended = Some(Box::new(when)));
}

/// The app's own keys (its menus), listed last in the shortcuts sheet.
pub fn set_app_keys(keys: &[(&str, &str)]) {
    STATE.with(|s| s.borrow_mut().app_keys = keys.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect());
}

/// The commands live in a window, best first.
pub fn live(window: Option<&gtk::Window>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.registered.retain(|r| r.widget.upgrade().is_some());
        s.registered
            .iter()
            .filter(|r| {
                r.widget.upgrade().is_some_and(|w| {
                    w.is_mapped()
                        && window.map_or(true, |win| w.root().and_then(|r| r.downcast::<gtk::Window>().ok()).as_ref() == Some(win))
                })
            })
            .flat_map(|r| r.commands.iter().map(|c| Entry { scope: r.scope, order: r.order, command: c.clone() }))
            .collect()
    });
    entries.sort_by(|a, b| (b.scope, b.order).cmp(&(a.scope, a.order)));
    entries
}

fn logging() -> bool {
    std::env::var("POLY_KEYS").is_ok_and(|v| !v.is_empty())
}

pub fn log(line: &str) {
    if logging() {
        crate::poly_verify::log(&format!("keys: {line}"));
    }
}

/// Runs the command a press belongs to, else toggles the `?` sheet, else the unhandled hooks.
pub fn route(press: &KeyPress, window: Option<&gtk::Window>, mut context: Context) -> bool {
    context.suspended |= STATE.with(|s| s.borrow().suspended.as_ref().is_some_and(|f| f()));
    if let Some((entry, digit)) = choose(press, &live(window), context) {
        (entry.command.run)(digit);
        log(&format!("{} → {}", KeySpec::parse(&entry.command.keys).caps().join("+"), entry.command.id));
        return true;
    }
    if press.key == "?" && !context.typing && !context.suspended && !press.cmd && !press.alt {
        let shown = !STATE.with(|s| s.borrow().sheet_shown);
        set_sheet(shown);
        log(&format!("? → shortcuts {}", if shown { "shown" } else { "hidden" }));
        return true;
    }
    // The hooks may register keys themselves: take them out while they run.
    let hooks = STATE.with(|s| std::mem::take(&mut s.borrow_mut().unhandled));
    let handled = hooks.iter().any(|h| h(press, window));
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let added = std::mem::take(&mut s.unhandled);
        s.unhandled = hooks;
        s.unhandled.extend(added);
    });
    handled
}

pub fn sheet_shown() -> bool {
    STATE.with(|s| s.borrow().sheet_shown)
}

pub fn set_sheet(shown: bool) {
    STATE.with(|s| s.borrow_mut().sheet_shown = shown);
    let listeners = STATE.with(|s| std::mem::take(&mut s.borrow_mut().sheet_listeners));
    for l in &listeners {
        l(shown);
    }
    STATE.with(|s| s.borrow_mut().sheet_listeners.extend(listeners));
}

/// What the sheet lists: each id and key once (the one that wins), by group, then the app's keys.
pub fn listed(window: Option<&gtk::Window>) -> Vec<(String, Vec<(Vec<String>, String)>)> {
    let mut seen = std::collections::HashSet::new();
    let mut groups: Vec<(String, Vec<(Vec<String>, String)>)> = Vec::new();
    for e in live(window).into_iter().filter(|e| e.scope != Scope::Overlay) {
        let c = &e.command;
        if c.hidden || !(c.when)() || !seen.insert(c.id.clone()) || !seen.insert(format!("key:{}", c.keys)) {
            continue;
        }
        let row = (KeySpec::parse(&c.keys).caps(), c.label.clone());
        match groups.iter_mut().find(|(g, _)| *g == c.group) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((c.group.clone(), vec![row])),
        }
    }
    let order = ["Move", "Page"];
    groups.sort_by_key(|(g, _)| (order.iter().position(|o| o == g).unwrap_or(order.len()), g.clone()));
    let app: Vec<_> = STATE.with(|s| s.borrow().app_keys.clone());
    if !app.is_empty() {
        groups.push(("App".into(), app.into_iter().map(|(k, l)| (KeySpec::parse(&k).caps(), l)).collect()));
    }
    groups
}

/// A press from a GDK key event.
pub fn press_from(key: gdk::Key, state: gdk::ModifierType) -> Option<KeyPress> {
    let name = match key {
        gdk::Key::Left => "left".to_string(),
        gdk::Key::Right => "right".into(),
        gdk::Key::Up => "up".into(),
        gdk::Key::Down => "down".into(),
        gdk::Key::Return | gdk::Key::KP_Enter => "return".into(),
        gdk::Key::space => "space".into(),
        gdk::Key::Escape => "esc".into(),
        gdk::Key::Tab => "tab".into(),
        k => k.to_unicode().filter(|c| !c.is_control())?.to_string(),
    };
    Some(KeyPress {
        key: name,
        shift: state.contains(gdk::ModifierType::SHIFT_MASK),
        cmd: state.contains(gdk::ModifierType::CONTROL_MASK),
        alt: state.contains(gdk::ModifierType::ALT_MASK),
    })
}

/// What has focus in a window.
pub fn context_of(window: Option<&gtk::Window>) -> Context {
    let focus = window.and_then(|w| gtk::prelude::GtkWindowExt::focus(w));
    let is = |t: glib::Type| focus.as_ref().is_some_and(|f| f.type_().is_a(t));
    let typing = focus.as_ref().is_some_and(|f| {
        f.is::<gtk::Text>() || f.downcast_ref::<gtk::TextView>().is_some_and(|t| t.is_editable())
    });
    Context {
        typing,
        owns_arrows: is(gtk::ListView::static_type()) || is(gtk::ColumnView::static_type()) || is(gtk::Scale::static_type())
            || is(gtk::ListBox::static_type()),
        owns_enter: is(gtk::Button::static_type()),
        suspended: false,
    }
}

/// Routes a window's key presses (capture phase, so keys work wherever focus is).
pub fn attach(window: &impl IsA<gtk::Window>) {
    let window = window.as_ref().clone();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let window = weak.upgrade();
        let Some(press) = press_from(key, state) else { return glib::Propagation::Proceed };
        if route(&press, window.as_ref(), context_of(window.as_ref())) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);
    start_feed();
}

/// Wraps content with the shortcuts sheet `?` opens over it.
pub fn with_shortcuts(content: &impl IsA<gtk::Widget>) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(content));
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.set_halign(gtk::Align::Center);
    holder.set_valign(gtk::Align::Center);
    overlay.add_overlay(&holder);
    let weak = holder.downgrade();
    let weak_overlay = overlay.downgrade();
    let rebuild = move |shown: bool| {
        let (Some(holder), Some(overlay)) = (weak.upgrade(), weak_overlay.upgrade()) else { return };
        while let Some(child) = holder.first_child() {
            holder.remove(&child);
        }
        if !shown {
            return;
        }
        let window = overlay.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        holder.append(&sheet(&listed(window.as_ref())));
    };
    STATE.with(|s| s.borrow_mut().sheet_listeners.push(Box::new(rebuild)));
    register(&holder, Scope::Overlay, vec![
        KeyCommand::new("shortcuts.close", "esc", "Close shortcuts", |_| set_sheet(false)).when(sheet_shown),
        KeyCommand::new("shortcuts.toggle", "?", "Close shortcuts", |_| set_sheet(false)).when(sheet_shown).hidden(),
    ]);
    overlay
}

thread_local! {
    static CSS: RefCell<bool> = const { RefCell::new(false) };
}

/// The kits' own surfaces (the shortcuts sheet, poly-navigation's cards), in theme colours.
pub fn ensure_css() {
    if CSS.with(|c| c.replace(true)) {
        return;
    }
    let Some(display) = gdk::Display::default() else { return };
    let provider = gtk::CssProvider::new();
    #[allow(deprecated)]
    provider.load_from_data(
        ".poly-surface { background-color: @theme_base_color; border-radius: 12px; \
         border: 1px solid @borders; box-shadow: 0 6px 18px rgba(0,0,0,0.18); }",
    );
    #[allow(deprecated)]
    gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION - 1);
}

fn sheet(groups: &[(String, Vec<(Vec<String>, String)>)]) -> gtk::Widget {
    ensure_css();
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.add_css_class("poly-surface");
    panel.set_size_request(480, -1);
    for m in [&panel] {
        m.set_margin_top(0);
    }
    let title = gtk::Label::new(Some("Keyboard shortcuts"));
    title.add_css_class("title-3");
    title.set_xalign(0.0);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inner.set_margin_top(18);
    inner.set_margin_bottom(18);
    inner.set_margin_start(20);
    inner.set_margin_end(20);
    inner.append(&title);
    for (group, rows) in groups {
        let g = gtk::Label::new(Some(group));
        g.add_css_class("dim-label");
        g.set_xalign(0.0);
        g.set_margin_top(8);
        inner.append(&g);
        for (caps, label) in rows {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let l = gtk::Label::new(Some(label));
            l.set_hexpand(true);
            l.set_xalign(0.0);
            let k = gtk::Label::new(Some(&caps.join(" + ")));
            k.add_css_class("dim-label");
            row.append(&l);
            row.append(&k);
            inner.append(&row);
        }
    }
    panel.append(&inner);
    panel.upcast()
}

thread_local! {
    static FEED_STARTED: RefCell<bool> = const { RefCell::new(false) };
}

/// Plays POLY_KEYS once: after poly-verify's ready in a snapshot, else after POLY_KEYS_AFTER.
pub fn start_feed() {
    let Some(spec) = crate::poly_verify::env_value("POLY_KEYS") else { return };
    if FEED_STARTED.with(|f| f.replace(true)) {
        return;
    }
    let tokens: Vec<String> = spec.split_whitespace().map(String::from).collect();
    let play = move || {
        for (i, token) in tokens.iter().cloned().enumerate() {
            glib::timeout_add_local_once(std::time::Duration::from_millis(400 * i as u64), move || press_token(&token));
        }
        tokens.len() as f64 * 0.4
    };
    if crate::poly_verify::arguments().iter().any(|a| a == "--snapshot") {
        crate::poly_verify::on_ready(play);
    } else {
        let after: f64 = crate::poly_verify::env_value("POLY_KEYS_AFTER").and_then(|v| v.parse().ok()).unwrap_or(1.5);
        glib::timeout_add_local_once(std::time::Duration::from_secs_f64(after), move || {
            play();
        });
    }
}

/// Plays one POLY_KEYS token as if it were typed in the active window.
pub fn press_token(token: &str) {
    if token == "wait" {
        return;
    }
    let Some(press) = KeyPress::from_token(token) else {
        log(&format!("{token}: not a key"));
        return;
    };
    let windows = gtk::Window::list_toplevels();
    let window = windows
        .iter()
        .filter_map(|w| w.clone().downcast::<gtk::Window>().ok())
        .find(|w| w.is_active())
        .or_else(|| windows.iter().filter_map(|w| w.clone().downcast::<gtk::Window>().ok()).find(|w| w.is_visible()));
    if !route(&press, window.as_ref(), context_of(window.as_ref())) {
        log(&format!("{token} → nothing took it"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(scope: Scope, order: u64, id: &str, keys: &str) -> Entry {
        Entry { scope, order, command: KeyCommand::new(id, keys, id, |_| {}) }
    }

    #[test]
    fn specs_and_priority() {
        assert_eq!(KeySpec::parse("shift+right").matches(&KeyPress { key: "right".into(), shift: true, ..Default::default() }), Some(0));
        assert_eq!(KeySpec::parse("right").matches(&KeyPress { key: "right".into(), shift: true, ..Default::default() }), None);
        assert_eq!(KeySpec::parse("1-9").matches(&KeyPress::new("7")), Some(7));
        assert_eq!(KeySpec::parse("cmd+[").caps(), vec!["Ctrl", "["]);
        assert!(KeySpec::parse("a").matches(&KeyPress::from_token("shift+a").unwrap()).is_some());
        assert!(KeySpec::parse("?").matches(&KeyPress::from_token("?").unwrap()).is_some());
        let mut entries = vec![entry(Scope::Page, 5, "page.down", "down"), entry(Scope::Card, 1, "card.down", "down"), entry(Scope::Overlay, 2, "o.esc", "esc")];
        entries.sort_by(|a, b| (b.scope, b.order).cmp(&(a.scope, a.order)));
        let pick = |t: &str, c: Context| choose(&KeyPress::from_token(t).unwrap(), &entries, c).map(|(e, _)| e.command.id);
        assert_eq!(pick("down", Context::default()).as_deref(), Some("card.down"));
        assert_eq!(pick("down", Context { owns_arrows: true, ..Default::default() }), None);
        assert_eq!(pick("down", Context { suspended: true, ..Default::default() }), None);
        assert_eq!(pick("esc", Context { suspended: true, ..Default::default() }).as_deref(), Some("o.esc"));
    }
}
