//! The app (GTK): its window, the list beside the open note, and poly-verify's headless runs.
//!
//!   xvfb-run -a ./notes --snapshot shot.png --size 1000x620
//!   POLY_OPEN="note:2 history" POLY_KEYS="esc s" xvfb-run -a ./notes --snapshot shot.png
//!   ./notes --check

use crate::poly_keys::{self, register, KeyCommand, Scope};
use crate::poly_verify::{self, Check};
use crate::store::store;
use gtk4 as gtk;
use gtk::prelude::*;

fn root() -> gtk::Widget {
    store().load();
    crate::poly_tokens::install();
    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&crate::notes::list()));
    paned.set_end_child(Some(&crate::note::page()));
    paned.set_resize_start_child(false);
    paned.set_shrink_start_child(false);
    register(&paned, Scope::Page, vec![
        KeyCommand::new("nav.back", "cmd+[", "Back", |_| {
            if let Some(n) = store().navigator.borrow().clone() {
                n.back()
            }
        })
        .group("Move")
        .when(|| store().navigator.borrow().as_ref().is_some_and(|n| n.can_go_back())),
        KeyCommand::new("nav.forward", "cmd+]", "Forward", |_| {
            if let Some(n) = store().navigator.borrow().clone() {
                n.forward()
            }
        })
        .group("Move")
        .when(|| store().navigator.borrow().as_ref().is_some_and(|n| n.can_go_forward())),
    ]);
    poly_keys::with_shortcuts(&paned).upcast()
}

fn checks() -> Vec<Check> {
    vec![
        Check::new("seed", "the demo notes load from the host, pinned first", || {
            let s = store();
            s.load();
            if let Some(e) = s.error.borrow().as_ref() {
                return Err(e.clone());
            }
            let notes = s.notes.borrow();
            let pinned = notes.iter().take_while(|n| n.pinned).count();
            let all_pinned = notes.iter().filter(|n| n.pinned).count();
            if notes.len() == 5 && pinned == all_pinned {
                Ok(format!("{} notes, {pinned} pinned first", notes.len()))
            } else {
                Err(format!("{} notes; pinned not first", notes.len()))
            }
        }),
        Check::new("platform", "settings, credentials and the browser loopback answer", || {
            use crate::poly_platform::{browser, credentials, Settings};
            let settings = Settings::open("poly-notes");
            settings.set("check", "kept");
            if Settings::open("poly-notes").get("check").as_deref() != Some("kept") {
                return Err("settings did not keep a value".into());
            }
            credentials::save("poly-notes", "agent", "s3cret")?;
            if credentials::load("poly-notes", "agent")?.as_deref() != Some("s3cret") {
                return Err("the credential store did not return the secret".into());
            }
            credentials::delete("poly-notes", "agent")?;
            let loopback = browser::Loopback::start("/callback")?;
            let uri = format!("{}?code=42", loopback.redirect_uri());
            browser::open(&uri)?;
            let addr = uri.trim_start_matches("http://").split('/').next().unwrap().to_string();
            std::thread::spawn(move || {
                use std::io::Write;
                if let Ok(mut s) = std::net::TcpStream::connect(addr) {
                    let _ = write!(s, "GET /callback?code=42 HTTP/1.1\r\nHost: x\r\n\r\n");
                }
            });
            let query = loopback.wait(std::time::Duration::from_secs(5))?;
            match query.get("code").map(String::as_str) {
                Some("42") => Ok("settings kept, secret stored and removed, loopback got code=42".into()),
                other => Err(format!("loopback got {other:?}")),
            }
        }),
        Check::new("cards", "a note's cards close when another note opens", || {
            let s = store();
            s.load();
            s.select(Some(1));
            s.cards.open(crate::store::NoteCard::History(1), "1");
            s.select(Some(2));
            if s.cards.cards().is_empty() { Ok("closed".into()) } else { Err(format!("still open: {:?}", s.cards.cards())) }
        }),
    ]
}

pub fn main() -> gtk::glib::ExitCode {
    poly_keys::set_app_keys(&[("cmd+[", "Back"), ("cmd+]", "Forward"), ("esc", "Close the card"), ("?", "These shortcuts")]);
    poly_verify::run(root, || *store().loaded.borrow(), checks());
    let app = gtk::Application::builder().application_id("dev.poly.examples.Notes").build();
    app.connect_activate(|app| {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Notes")
            .default_width(1000)
            .default_height(620)
            .child(&root())
            .build();
        poly_keys::attach(&window);
        window.present();
    });
    app.run_with_args::<&str>(&[])
}
