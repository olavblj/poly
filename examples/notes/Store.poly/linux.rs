//! The notes and where the person is (GTK). Notes come from the Rust host over JSON lines.

use crate::poly_navigation::{CardStack, Navigator};
use serde::Deserialize;
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    rc::Rc,
};

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub edits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoteCard {
    History(i64),
    Share(i64),
}

impl NoteCard {
    pub fn title(&self) -> String {
        match self {
            NoteCard::History(_) => "History".into(),
            NoteCard::Share(_) => "Share".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub selected: Option<i64>,
    pub cards: Vec<NoteCard>,
}

/// One running notes-host: a request line out, an answer line back.
struct Host {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Host {
    fn start() -> Result<Host, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let host = exe.with_file_name("notes-host");
        let data = crate::poly_verify::data_dir("poly-notes");
        let mut child = Command::new(&host)
            .arg("--data")
            .arg(&data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", host.display()))?;
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Host { _child: child, input, output })
    }

    fn ask(&mut self, request: &serde_json::Value) -> Result<Vec<Note>, String> {
        writeln!(self.input, "{request}").map_err(|e| e.to_string())?;
        self.input.flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(|e| e.to_string())?;
        let answer: serde_json::Value = serde_json::from_str(&line).map_err(|e| format!("host: {e}"))?;
        if answer["ok"] != true {
            return Err(answer["error"].as_str().unwrap_or("host error").to_string());
        }
        serde_json::from_value(answer["notes"].clone()).map_err(|e| e.to_string())
    }
}

pub struct Store {
    host: RefCell<Option<Host>>,
    pub notes: RefCell<Vec<Note>>,
    pub selected: RefCell<Option<i64>>,
    pub loaded: RefCell<bool>,
    pub error: RefCell<Option<String>>,
    pub cards: Rc<CardStack<NoteCard>>,
    pub navigator: RefCell<Option<Rc<Navigator<Place>>>>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

thread_local! {
    static STORE: Rc<Store> = Rc::new(Store {
        host: RefCell::new(None),
        notes: RefCell::default(),
        selected: RefCell::default(),
        loaded: RefCell::new(false),
        error: RefCell::default(),
        cards: CardStack::new(),
        navigator: RefCell::new(None),
        listeners: RefCell::default(),
    });
}

pub fn store() -> Rc<Store> {
    STORE.with(|s| s.clone())
}

impl Store {
    /// Starts the host, reads the notes and applies POLY_OPEN (`note:ID`, `history`, `share`).
    pub fn load(self: &Rc<Self>) {
        if *self.loaded.borrow() {
            return;
        }
        match Host::start().and_then(|mut h| {
            let notes = h.ask(&serde_json::json!({"op": "list"}))?;
            Ok((h, notes))
        }) {
            Ok((host, notes)) => {
                *self.host.borrow_mut() = Some(host);
                *self.notes.borrow_mut() = notes;
            }
            Err(e) => *self.error.borrow_mut() = Some(e),
        }
        let open = crate::poly_verify::open::value("note").and_then(|v| v.parse().ok());
        let remembered = crate::poly_platform::Settings::open("poly-notes").get("selected").and_then(|v| v.parse().ok());
        let first = self.notes.borrow().first().map(|n| n.id);
        *self.selected.borrow_mut() = open.or(remembered).or(first);
        if let Some(id) = *self.selected.borrow() {
            if crate::poly_verify::open::has("history") {
                self.cards.open(NoteCard::History(id), &id.to_string());
            }
            if crate::poly_verify::open::has("share") {
                self.cards.open(NoteCard::Share(id), &id.to_string());
            }
        }
        *self.loaded.borrow_mut() = true;
        let me = Rc::downgrade(self);
        let me2 = Rc::downgrade(self);
        let navigator = Navigator::new(
            move || me.upgrade().map(|s| s.place()).unwrap_or(Place { selected: None, cards: vec![] }),
            move |p| {
                if let Some(s) = me2.upgrade() {
                    s.set_place(p)
                }
            },
        );
        navigator.start();
        let n = Rc::downgrade(&navigator);
        self.cards.connect_changed(move || {
            if let Some(n) = n.upgrade() {
                n.changed()
            }
        });
        *self.navigator.borrow_mut() = Some(navigator);
        self.notify();
    }

    pub fn place(&self) -> Place {
        Place { selected: *self.selected.borrow(), cards: self.cards.cards() }
    }

    fn set_place(&self, place: Place) {
        *self.selected.borrow_mut() = place.selected;
        self.cards.set(place.cards, place.selected.map(|s| s.to_string()).as_deref());
        self.notify();
    }

    pub fn note(&self) -> Option<Note> {
        let id = (*self.selected.borrow())?;
        self.notes.borrow().iter().find(|n| n.id == id).cloned()
    }

    pub fn select(&self, id: Option<i64>) {
        if *self.selected.borrow() == id {
            return;
        }
        *self.selected.borrow_mut() = id;
        if let Some(id) = id {
            crate::poly_platform::Settings::open("poly-notes").set("selected", &id.to_string());
        }
        self.cards.page_changed(id.map(|i| i.to_string()).as_deref());
        if let Some(n) = self.navigator.borrow().as_ref() {
            n.changed();
        }
        self.notify();
    }

    /// Moves the selection through the list (pinned first, as the host orders it).
    pub fn move_by(&self, delta: i64) {
        let ids: Vec<i64> = self.notes.borrow().iter().map(|n| n.id).collect();
        if ids.is_empty() {
            return;
        }
        let at = self.selected.borrow().and_then(|s| ids.iter().position(|&i| i == s));
        let next = match at {
            Some(i) => (i as i64 + delta).clamp(0, ids.len() as i64 - 1) as usize,
            None => 0,
        };
        self.select(Some(ids[next]));
    }

    pub fn toggle_pin(&self) {
        let Some(id) = *self.selected.borrow() else { return };
        let answer = self.host.borrow_mut().as_mut().map(|h| h.ask(&serde_json::json!({"op": "pin", "id": id})));
        match answer {
            Some(Ok(notes)) => *self.notes.borrow_mut() = notes,
            Some(Err(e)) => *self.error.borrow_mut() = Some(e),
            None => {}
        }
        self.notify();
    }

    pub fn connect_changed(&self, f: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(f));
    }

    pub fn notify(&self) {
        let listeners = self.listeners.borrow().clone();
        for l in listeners {
            l();
        }
    }
}
