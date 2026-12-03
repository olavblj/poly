//! The list of notes, pinned first (GTK). ↑ ↓ (j k) move, p pins.

use crate::poly_keys::{register, KeyCommand, Scope};
use crate::store::store;
use gtk4 as gtk;
use gtk::prelude::*;
use std::{cell::Cell, rc::Rc};

pub fn list() -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    let scroller = gtk::ScrolledWindow::builder().child(&list).width_request(240).vexpand(true).build();
    let filling = Rc::new(Cell::new(false));
    let fill = {
        let list = list.downgrade();
        let filling = filling.clone();
        move || {
            let Some(list) = list.upgrade() else { return };
            filling.set(true);
            while let Some(row) = list.first_child() {
                list.remove(&row);
            }
            let s = store();
            let notes = s.notes.borrow().clone();
            let selected = *s.selected.borrow();
            for (i, note) in notes.iter().enumerate() {
                if i == 0 || notes[i - 1].pinned != note.pinned {
                    let header = gtk::Label::new(Some(if note.pinned { "Pinned" } else { "Notes" }));
                    header.add_css_class("dim-label");
                    header.add_css_class("caption-heading");
                    header.set_xalign(0.0);
                    header.set_margin_top(10);
                    header.set_margin_start(6);
                    let row = gtk::ListBoxRow::builder().child(&header).selectable(false).activatable(false).build();
                    list.append(&row);
                }
                let title = gtk::Label::new(Some(&note.title));
                title.set_xalign(0.0);
                title.add_css_class("heading");
                let body = gtk::Label::new(Some(&note.body));
                body.set_xalign(0.0);
                body.set_ellipsize(gtk::pango::EllipsizeMode::End);
                body.add_css_class("dim-label");
                let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
                column.set_margin_top(4);
                column.set_margin_bottom(4);
                column.append(&title);
                column.append(&body);
                let row = gtk::ListBoxRow::builder().child(&column).name(note.id.to_string()).build();
                list.append(&row);
                if Some(note.id) == selected {
                    list.select_row(Some(&row));
                }
            }
            filling.set(false);
        }
    };
    fill();
    store().connect_changed(fill);
    list.connect_row_selected(move |_, row| {
        if filling.get() {
            return;
        }
        if let Some(id) = row.and_then(|r| r.widget_name().parse().ok()) {
            store().select(Some(id));
        }
    });
    register(&scroller, Scope::Section, vec![
        KeyCommand::new("list.down", "down", "Next note", |_| store().move_by(1)).group("Move"),
        KeyCommand::new("list.up", "up", "Previous note", |_| store().move_by(-1)).group("Move"),
        KeyCommand::new("list.j", "j", "Next note", |_| store().move_by(1)).group("Move").hidden(),
        KeyCommand::new("list.k", "k", "Previous note", |_| store().move_by(-1)).group("Move").hidden(),
        KeyCommand::new("list.pin", "p", "Pin or unpin", |_| store().toggle_pin()).when(|| store().selected.borrow().is_some()),
    ]);
    scroller.upcast()
}
