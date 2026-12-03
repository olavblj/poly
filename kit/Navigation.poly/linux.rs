//! poly-navigation for GTK4 (Linux): the same three pieces as on macOS and Windows.
//!
//! `Navigator<P>` — ONE back/forward history of places (a value the app defines). Call
//! `changed()` whenever something a place is made of changes; changes that arrive together make
//! one entry. `start()` once launch has settled. `back()`, `forward()`, `can_go_back()`.
//!
//! `CardStack<R>` — sub-page cards that belong to the page that opened them: `open(r, page)`
//! continues the session from the same page and starts a new one from another;
//! `page_changed(page)` closes cards of a page that is gone; `escape()` closes the top card.
//! `card_layer(&stack, &content, title, card)` draws the top card over the content with ‹ and ×.
//!
//! Esc chain: `escape_step(&widget, || …)` adds a step for the widget's window while it is
//! mapped; Esc (a key nothing else took, through poly-keys) runs the steps innermost (latest)
//! first until one closes something.

use gtk4 as gtk;
use gtk::{glib, prelude::*};
use std::{cell::RefCell, rc::Rc};

type Listener = Rc<dyn Fn()>;

pub struct Navigator<P: Clone + PartialEq + 'static> {
    past: RefCell<Vec<P>>,
    ahead: RefCell<Vec<P>>,
    current: RefCell<Option<P>>,
    read: Box<dyn Fn() -> P>,
    apply: Box<dyn Fn(P)>,
    started: RefCell<bool>,
    scheduled: RefCell<bool>,
    restoring: RefCell<bool>,
    listeners: RefCell<Vec<Listener>>,
    pub limit: usize,
}

impl<P: Clone + PartialEq + 'static> Navigator<P> {
    pub fn new(read: impl Fn() -> P + 'static, restore: impl Fn(P) + 'static) -> Rc<Self> {
        Rc::new(Navigator {
            past: RefCell::default(),
            ahead: RefCell::default(),
            current: RefCell::default(),
            read: Box::new(read),
            apply: Box::new(restore),
            started: RefCell::new(false),
            scheduled: RefCell::new(false),
            restoring: RefCell::new(false),
            listeners: RefCell::default(),
            limit: 200,
        })
    }

    /// Starts keeping history; until then places update without entries.
    pub fn start(&self) {
        *self.started.borrow_mut() = true;
        *self.current.borrow_mut() = Some((self.read)());
    }

    /// Something a place is made of changed: read it once, on the next main-loop turn.
    pub fn changed(self: &Rc<Self>) {
        if self.scheduled.replace(true) {
            return;
        }
        let me = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(me) = me.upgrade() {
                me.scheduled.replace(false);
                me.record();
            }
        });
    }

    /// Reads the place now.
    pub fn record(&self) {
        if *self.restoring.borrow() {
            return;
        }
        let now = (self.read)();
        if self.current.borrow().as_ref() == Some(&now) {
            return;
        }
        let before = self.current.replace(Some(now));
        if let (Some(before), true) = (before, *self.started.borrow()) {
            let mut past = self.past.borrow_mut();
            past.push(before);
            let excess = past.len().saturating_sub(self.limit);
            past.drain(..excess);
            self.ahead.borrow_mut().clear();
        }
        self.notify();
    }

    pub fn can_go_back(&self) -> bool {
        !self.past.borrow().is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.ahead.borrow().is_empty()
    }
    pub fn past(&self) -> Vec<P> {
        self.past.borrow().clone()
    }
    pub fn ahead(&self) -> Vec<P> {
        self.ahead.borrow().clone()
    }

    pub fn back(&self) {
        let Some(to) = self.past.borrow_mut().pop() else { return };
        let now = self.current.borrow().clone().unwrap_or_else(|| (self.read)());
        self.ahead.borrow_mut().push(now);
        self.restore(to);
    }

    pub fn forward(&self) {
        let Some(to) = self.ahead.borrow_mut().pop() else { return };
        let now = self.current.borrow().clone().unwrap_or_else(|| (self.read)());
        self.past.borrow_mut().push(now);
        self.restore(to);
    }

    fn restore(&self, place: P) {
        self.restoring.replace(true);
        self.current.replace(Some(place.clone()));
        (self.apply)(place);
        self.restoring.replace(false);
        self.notify();
    }

    /// Called after every change of history (to update Back/Forward buttons).
    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }

    fn notify(&self) {
        let listeners = self.listeners.borrow().clone();
        for l in listeners {
            l();
        }
    }
}

/// Sub-page cards over the page that opened them.
pub struct CardStack<R: Clone + PartialEq + 'static> {
    cards: RefCell<Vec<R>>,
    origin: RefCell<Option<String>>,
    listeners: RefCell<Vec<Listener>>,
}

impl<R: Clone + PartialEq + 'static> CardStack<R> {
    pub fn new() -> Rc<Self> {
        Rc::new(CardStack { cards: RefCell::default(), origin: RefCell::default(), listeners: RefCell::default() })
    }

    pub fn cards(&self) -> Vec<R> {
        self.cards.borrow().clone()
    }
    pub fn top(&self) -> Option<R> {
        self.cards.borrow().last().cloned()
    }
    /// The card under the top one: what ‹ goes back to.
    pub fn previous(&self) -> Option<R> {
        let cards = self.cards.borrow();
        (cards.len() > 1).then(|| cards[cards.len() - 2].clone())
    }
    pub fn origin(&self) -> Option<String> {
        self.origin.borrow().clone()
    }

    /// Opens a card over `page`: the same page continues the session, another starts a new one.
    pub fn open(&self, route: R, page: &str) {
        {
            let mut cards = self.cards.borrow_mut();
            if self.origin.borrow().as_deref() != Some(page) || cards.is_empty() {
                *self.origin.borrow_mut() = Some(page.to_string());
                *cards = vec![route];
            } else if cards.last() != Some(&route) {
                cards.push(route);
            } else {
                return;
            }
        }
        self.notify();
    }

    pub fn back(&self) {
        let empty = {
            let mut cards = self.cards.borrow_mut();
            if cards.pop().is_none() {
                return;
            }
            cards.is_empty()
        };
        if empty {
            self.origin.replace(None);
        }
        self.notify();
    }

    pub fn close(&self) {
        let had = !self.cards.borrow().is_empty();
        self.cards.borrow_mut().clear();
        self.origin.replace(None);
        if had {
            self.notify();
        }
    }

    /// The page under the cards changed: cards that belonged to another page close.
    pub fn page_changed(&self, page: Option<&str>) {
        if !self.cards.borrow().is_empty() && self.origin.borrow().as_deref() != page {
            self.close();
        }
    }

    /// For an Esc chain: closes the top card. True if there was one.
    pub fn escape(&self) -> bool {
        if self.cards.borrow().is_empty() {
            return false;
        }
        self.back();
        true
    }

    /// Replaces the cards (restoring a history place).
    pub fn set(&self, cards: Vec<R>, page: Option<&str>) {
        let empty = cards.is_empty();
        self.cards.replace(cards);
        self.origin.replace(if empty { None } else { page.map(String::from) });
        self.notify();
    }

    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }

    fn notify(&self) {
        let listeners = self.listeners.borrow().clone();
        for l in listeners {
            l();
        }
    }
}

/// Draws the stack's top card over `content`: a header with ‹ (the previous card's title) and ×,
/// then the card. Esc closes the top card; Ctrl+[ goes back a card.
pub fn card_layer<R: Clone + PartialEq + 'static>(
    stack: &Rc<CardStack<R>>,
    content: &impl IsA<gtk::Widget>,
    title: impl Fn(&R) -> String + 'static,
    card: impl Fn(&R) -> gtk::Widget + 'static,
) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(content));
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.set_margin_top(16);
    holder.set_margin_bottom(16);
    holder.set_margin_start(16);
    holder.set_margin_end(16);
    holder.set_visible(false);
    overlay.add_overlay(&holder);
    let weak_stack = Rc::downgrade(stack);
    let weak_holder = holder.downgrade();
    let render = Rc::new(move || {
        let (Some(stack), Some(holder)) = (weak_stack.upgrade(), weak_holder.upgrade()) else { return };
        while let Some(child) = holder.first_child() {
            holder.remove(&child);
        }
        let Some(top) = stack.top() else {
            holder.set_visible(false);
            return;
        };
        holder.set_visible(true);
        crate::poly_keys::ensure_css();
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("poly-surface");
        panel.set_vexpand(true);
        let header = gtk::CenterBox::new();
        header.set_margin_top(8);
        header.set_margin_bottom(8);
        header.set_margin_start(8);
        header.set_margin_end(8);
        if let Some(previous) = stack.previous() {
            let back = gtk::Button::with_label(&format!("‹ {}", title(&previous)));
            back.add_css_class("flat");
            let s = Rc::downgrade(&stack);
            back.connect_clicked(move |_| {
                if let Some(s) = s.upgrade() {
                    s.back();
                }
            });
            header.set_start_widget(Some(&back));
        }
        let name = gtk::Label::new(Some(&title(&top)));
        name.add_css_class("heading");
        header.set_center_widget(Some(&name));
        let close = gtk::Button::with_label("×");
        close.add_css_class("flat");
        close.set_tooltip_text(Some("Close"));
        let s = Rc::downgrade(&stack);
        close.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                s.close();
            }
        });
        header.set_end_widget(Some(&close));
        panel.append(&header);
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let body = card(&top);
        body.set_vexpand(true);
        panel.append(&body);
        holder.append(&panel);
    });
    let r = render.clone();
    stack.connect_changed(move || r());
    render();
    let s = Rc::downgrade(stack);
    escape_step(&holder, move || s.upgrade().is_some_and(|s| s.escape()));
    let s = Rc::downgrade(stack);
    let s2 = Rc::downgrade(stack);
    crate::poly_keys::register(&holder, crate::poly_keys::Scope::Card, vec![crate::poly_keys::KeyCommand::new(
        "card.back",
        "cmd+[",
        "Previous card",
        move |_| {
            if let Some(s) = s.upgrade() {
                s.back();
            }
        },
    )
    .group("Move")
    .when(move || s2.upgrade().is_some_and(|s| s.previous().is_some()))]);
    overlay
}

struct Step {
    widget: glib::WeakRef<gtk::Widget>,
    order: u64,
    run: Rc<dyn Fn() -> bool>,
}

thread_local! {
    static STEPS: RefCell<(u64, Vec<Step>)> = RefCell::new((0, Vec::new()));
    static INSTALLED: RefCell<bool> = const { RefCell::new(false) };
}

/// Adds a step to the Esc chain of the widget's window, while the widget is mapped.
pub fn escape_step(widget: &impl IsA<gtk::Widget>, step: impl Fn() -> bool + 'static) {
    let widget = widget.as_ref().clone();
    STEPS.with(|s| {
        let mut s = s.borrow_mut();
        s.0 += 1;
        let order = s.0;
        s.1.push(Step { widget: widget.downgrade(), order, run: Rc::new(step) });
    });
    if !INSTALLED.with(|i| i.replace(true)) {
        crate::poly_keys::on_unhandled(|press, window| press.key == "esc" && !press.cmd && !press.alt && escape(window));
    }
}

/// Runs the window's Esc chain, innermost first. True when a step closed something.
pub fn escape(window: Option<&gtk::Window>) -> bool {
    let mut steps: Vec<(u64, Rc<dyn Fn() -> bool>)> = STEPS.with(|s| {
        let mut s = s.borrow_mut();
        s.1.retain(|st| st.widget.upgrade().is_some());
        s.1.iter()
            .filter(|st| {
                st.widget.upgrade().is_some_and(|w| {
                    w.is_mapped()
                        && window.map_or(true, |win| w.root().and_then(|r| r.downcast::<gtk::Window>().ok()).as_ref() == Some(win))
                })
            })
            .map(|st| (st.order, st.run.clone()))
            .collect()
    });
    steps.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, step) in steps {
        if step() {
            crate::poly_keys::log("Esc → escape chain");
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_belong_to_their_page() {
        let stack = CardStack::<&str>::new();
        stack.open("review", "item-1");
        stack.open("check", "item-1");
        assert_eq!(stack.cards(), vec!["review", "check"]);
        assert_eq!(stack.previous(), Some("review"));
        stack.page_changed(Some("item-1"));
        assert_eq!(stack.cards().len(), 2);
        stack.open("task", "item-2");
        assert_eq!(stack.cards(), vec!["task"]);
        assert!(stack.escape() && stack.cards().is_empty() && !stack.escape());
        stack.open("a", "item-3");
        stack.page_changed(Some("item-4"));
        assert!(stack.cards().is_empty());
    }

    #[test]
    fn one_history() {
        let place = Rc::new(RefCell::new(1));
        let (r, w) = (place.clone(), place.clone());
        let nav = Navigator::new(move || *r.borrow(), move |p| *w.borrow_mut() = p);
        *place.borrow_mut() = 2;
        nav.record();
        assert!(!nav.can_go_back());
        nav.start();
        *place.borrow_mut() = 3;
        nav.record();
        *place.borrow_mut() = 4;
        nav.record();
        nav.record();
        assert_eq!(nav.past(), vec![2, 3]);
        nav.back();
        assert_eq!((*place.borrow(), nav.ahead()), (3, vec![4]));
        nav.forward();
        assert_eq!(*place.borrow(), 4);
        nav.back();
        *place.borrow_mut() = 9;
        nav.record();
        assert!(nav.ahead().is_empty());
    }
}
