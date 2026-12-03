//! The Notes host: every rule and all data, shared by the macOS, Windows and Linux clients.
//!
//! A client starts `notes-host --data DIR` beside its own executable and talks JSON lines over
//! stdin/stdout: one request line in, one answer line out.
//!
//!   {"op":"list"}            -> {"ok":true,"notes":[…]}
//!   {"op":"pin","id":2}      -> {"ok":true,"notes":[…]}   (toggles; pinned notes list first)
//!   {"op":"edit","id":2,"body":"…"} -> {"ok":true,"notes":[…]} (records an edit in the history)
//!   anything else            -> {"ok":false,"error":"…"}
//!
//! Notes live in DIR/notes.json, seeded on first use. Clients pass a throwaway DIR in headless
//! runs (poly-verify), so snapshots and checks never touch a person's notes.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    /// Newest first.
    pub edits: Vec<String>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Request {
    List,
    Pin { id: i64 },
    Edit { id: i64, body: String },
}

pub struct Store {
    path: PathBuf,
    notes: Vec<Note>,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<Store> {
        fs::create_dir_all(dir)?;
        let path = dir.join("notes.json");
        let notes = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => seed(),
            Err(e) => return Err(e),
        };
        Ok(Store { path, notes })
    }

    fn save(&self) -> io::Result<()> {
        fs::write(&self.path, serde_json::to_vec_pretty(&self.notes)?)
    }

    /// Pinned first, then by id.
    pub fn list(&self) -> Vec<Note> {
        let mut notes = self.notes.clone();
        notes.sort_by_key(|n| (!n.pinned, n.id));
        notes
    }

    fn find(&mut self, id: i64) -> Result<&mut Note, String> {
        self.notes
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("no note {id}"))
    }

    pub fn answer(&mut self, line: &str) -> serde_json::Value {
        let result = serde_json::from_str::<Request>(line)
            .map_err(|e| format!("bad request: {e}"))
            .and_then(|request| {
                match request {
                    Request::List => {}
                    Request::Pin { id } => {
                        let note = self.find(id)?;
                        note.pinned = !note.pinned;
                        let edit = if note.pinned { "Pinned" } else { "Unpinned" };
                        note.edits.insert(0, edit.into());
                        self.save().map_err(|e| e.to_string())?;
                    }
                    Request::Edit { id, body } => {
                        if body.trim().is_empty() {
                            return Err("a note needs some text".into());
                        }
                        let note = self.find(id)?;
                        note.body = body;
                        note.edits.insert(0, "Edited".into());
                        self.save().map_err(|e| e.to_string())?;
                    }
                }
                Ok(self.list())
            });
        match result {
            Ok(notes) => serde_json::json!({"ok": true, "notes": notes}),
            Err(error) => serde_json::json!({"ok": false, "error": error}),
        }
    }
}

fn seed() -> Vec<Note> {
    let note = |id, title: &str, body: &str, pinned, edits: &[&str]| Note {
        id,
        title: title.into(),
        body: body.into(),
        pinned,
        edits: edits.iter().map(|s| s.to_string()).collect(),
    };
    vec![
        note(
            1,
            "Groceries",
            "Oat milk, lemons, rye bread, coffee beans.",
            true,
            &["Added coffee beans", "Created"],
        ),
        note(
            2,
            "Trip to Lisbon",
            "Book the 9:40 train to the airport. Pack the adapter.",
            true,
            &["Train time", "Packing", "Created"],
        ),
        note(
            3,
            "Ideas",
            "A keyboard-first notes app that runs on every platform.",
            false,
            &["Created"],
        ),
        note(
            4,
            "Reading",
            "Finish the chapter on type inference.",
            false,
            &["Created"],
        ),
        note(
            5,
            "Garden",
            "Water the basil every other day.",
            false,
            &["Basil", "Created"],
        ),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = match args.as_slice() {
        [flag, dir] if flag == "--data" => PathBuf::from(dir),
        _ => {
            eprintln!("usage: notes-host --data DIR");
            std::process::exit(2);
        }
    };
    let mut store = match Store::open(&dir) {
        Ok(store) => store,
        Err(e) => {
            eprintln!("notes-host: {}: {e}", dir.display());
            std::process::exit(1);
        }
    };
    let stdout = io::stdout();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let answer = store.answer(&line);
        let mut out = stdout.lock();
        if writeln!(out, "{answer}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_edits_and_keeps_them() {
        let dir = std::env::temp_dir().join(format!("notes-host-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.list().iter().filter(|n| n.pinned).count(), 2);
        let answer = store.answer(r#"{"op":"pin","id":3}"#);
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["notes"][2]["id"], 3, "pinned notes list first");
        assert_eq!(
            store.answer(r#"{"op":"edit","id":3,"body":" "}"#)["ok"],
            false
        );
        assert_eq!(
            store.answer(r#"{"op":"pin","id":99}"#)["error"],
            "no note 99"
        );
        assert_eq!(store.answer("nonsense")["ok"], false);
        let reopened = Store::open(&dir).unwrap();
        assert!(reopened
            .list()
            .iter()
            .any(|n| n.id == 3 && n.pinned && n.edits[0] == "Pinned"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
