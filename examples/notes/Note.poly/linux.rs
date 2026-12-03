//! The open note and its cards (GTK): h History, s Share, Esc closes, Ctrl+[ goes back a card.

use crate::poly_keys::{register, KeyCommand, Scope};
use crate::poly_navigation::card_layer;
use crate::store::{store, NoteCard};
use gtk4 as gtk;
use gtk::prelude::*;

fn open(card: fn(i64) -> NoteCard) {
    let s = store();
    let id = *s.selected.borrow();
    if let Some(id) = id {
        s.cards.open(card(id), &id.to_string());
    }
}

pub fn page() -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 14);
    page.set_margin_top(28);
    page.set_margin_start(28);
    page.set_margin_end(28);
    page.set_hexpand(true);
    let fill = {
        let page = page.downgrade();
        move || {
            let Some(page) = page.upgrade() else { return };
            while let Some(child) = page.first_child() {
                page.remove(&child);
            }
            let s = store();
            if let Some(error) = s.error.borrow().as_ref() {
                page.append(&gtk::Label::new(Some(&format!("Could not read the notes: {error}"))));
                return;
            }
            let Some(note) = s.note() else {
                page.append(&gtk::Label::new(Some("No note selected")));
                return;
            };
            let title = gtk::Label::new(Some(&note.title));
            title.add_css_class("title-1");
            title.add_css_class("token-title");
            title.set_xalign(0.0);
            let body = gtk::Label::new(Some(&note.body));
            body.set_xalign(0.0);
            body.set_wrap(true);
            body.add_css_class("token-body");
            let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let history = gtk::Button::with_label("History");
            history.connect_clicked(|_| open(NoteCard::History));
            let share = gtk::Button::with_label("Share");
            share.connect_clicked(|_| open(NoteCard::Share));
            buttons.append(&history);
            buttons.append(&share);
            let hint = gtk::Label::new(Some("h history · s share · p pin · ? shortcuts"));
            hint.add_css_class("dim-label");
            hint.set_xalign(0.0);
            for w in [title.upcast_ref::<gtk::Widget>(), body.upcast_ref(), buttons.upcast_ref(), hint.upcast_ref()] {
                page.append(w);
            }
        }
    };
    fill();
    store().connect_changed(fill);
    register(&page, Scope::Page, vec![
        KeyCommand::new("note.history", "h", "History", |_| open(NoteCard::History)),
        KeyCommand::new("note.share", "s", "Share", |_| open(NoteCard::Share)),
    ]);
    card_layer(&store().cards, &page, |c| c.title(), |card| match card {
        NoteCard::History(id) => history_card(*id),
        NoteCard::Share(id) => share_card(*id),
    })
    .upcast()
}

fn history_card(id: i64) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_margin_top(16);
    list.set_margin_start(16);
    list.set_margin_end(16);
    list.set_valign(gtk::Align::Start);
    let edits = store().notes.borrow().iter().find(|n| n.id == id).map(|n| n.edits.clone()).unwrap_or_default();
    for (i, edit) in edits.iter().enumerate() {
        let label = gtk::Label::new(Some(&format!("{} {edit}", if i == 0 { "●" } else { "○" })));
        label.set_xalign(0.0);
        label.set_margin_top(8);
        label.set_margin_bottom(8);
        label.set_margin_start(10);
        list.append(&label);
    }
    list.upcast()
}

fn share_card(id: i64) -> gtk::Widget {
    let title = store().notes.borrow().iter().find(|n| n.id == id).map(|n| n.title.clone()).unwrap_or_default();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.set_margin_top(20);
    column.set_margin_start(20);
    let heading = gtk::Label::new(Some(&format!("Share “{title}”")));
    heading.add_css_class("heading");
    heading.set_xalign(0.0);
    let detail = gtk::Label::new(Some("Copy a link, or send it to a contact."));
    detail.add_css_class("dim-label");
    detail.set_xalign(0.0);
    column.append(&heading);
    column.append(&detail);
    column.upcast()
}
