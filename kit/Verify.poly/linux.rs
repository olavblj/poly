//! poly-verify for GTK4 (Linux): the same contract as on macOS and Windows.
//!
//! Call it first thing in `main`, before building the GTK application:
//!
//! ```ignore
//! poly_verify::run(
//!     || shell::root(),                      // what a snapshot draws
//!     || store::loaded(),                    // when the page is worth drawing
//!     vec![poly_verify::Check::new("seed", "the demo notes load", || Ok("5 notes".into()))],
//! );
//! ```
//!
//! `App --snapshot OUT.png [--size 1440x900] [--wait 10] [--appearance light|dark]` draws the
//! root in a window of that size, waits until ready, plays POLY_KEYS, captures, exits 0 (3 if it
//! was never ready, 1 if no image). GTK has no off-screen windows: run it under Xvfb
//! (`xvfb-run -a App --snapshot …`) so nothing shows on a person's screen.
//! `App --check [NAME|list]` runs checks: "ok NAME: …" / "FAIL NAME: …", exit 1 on a failure.
//!
//! Headless runs (those two, or POLY_HEADLESS=1) keep data in a throwaway folder
//! (`data_dir`, `config_dir`) and `network_allowed()` is false unless POLY_ALLOW_NETWORK=1:
//! check it before any request, and pass it on to helper processes (they inherit the env).
//! POLY_OPEN tokens: `open::value("note")`, `open::has("history")`.
//!
//! The crate needs `gtk4 = "0.9"`.

use gtk4 as gtk;
use gtk::prelude::*;
use std::{
    cell::RefCell,
    env,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

pub fn arguments() -> Vec<String> {
    env::args().collect()
}

pub fn env_value(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}

pub fn value_after(flag: &str) -> Option<String> {
    let args = arguments();
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).filter(|v| !v.starts_with("--")).cloned()
}

/// A --snapshot or --check run, or POLY_HEADLESS=1.
pub fn headless() -> bool {
    let args = arguments();
    args.iter().any(|a| a == "--snapshot" || a == "--check") || env_value("POLY_HEADLESS").as_deref() == Some("1")
}

/// False in headless runs unless POLY_ALLOW_NETWORK=1.
pub fn network_allowed() -> bool {
    !headless() || env_value("POLY_ALLOW_NETWORK").as_deref() == Some("1")
}

fn headless_root() -> PathBuf {
    env::temp_dir().join(format!("poly-headless-{}", std::process::id()))
}

/// Where the app keeps its data: XDG_DATA_HOME/APP, or a throwaway folder in headless runs.
pub fn data_dir(app: &str) -> PathBuf {
    let dir = if headless() {
        headless_root().join("data")
    } else {
        gtk::glib::user_data_dir().join(app)
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Where the app keeps its settings: XDG_CONFIG_HOME/APP, or a throwaway folder in headless runs.
pub fn config_dir(app: &str) -> PathBuf {
    let dir = if headless() {
        headless_root().join("config")
    } else {
        gtk::glib::user_config_dir().join(app)
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn log(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

/// POLY_OPEN, split into tokens: "settings tab:plan" is [settings, tab=plan].
pub mod open {
    #[derive(Debug, Clone, PartialEq)]
    pub struct Token {
        pub name: String,
        pub value: Option<String>,
    }

    pub fn parse(text: &str) -> Vec<Token> {
        text.split_whitespace()
            .map(|t| match t.split_once(':') {
                Some((n, v)) => Token { name: n.into(), value: Some(v.into()) },
                None => Token { name: t.into(), value: None },
            })
            .collect()
    }

    pub fn tokens() -> Vec<Token> {
        parse(&super::env_value("POLY_OPEN").unwrap_or_default())
    }

    pub fn has(name: &str) -> bool {
        tokens().iter().any(|t| t.name == name)
    }

    pub fn value(name: &str) -> Option<String> {
        tokens().into_iter().find(|t| t.name == name).and_then(|t| t.value)
    }
}

/// A named assertion about the app's state, run with `App --check NAME`.
pub struct Check {
    pub name: String,
    pub summary: String,
    run: Box<dyn Fn() -> Result<String, String>>,
}

impl Check {
    pub fn new(name: &str, summary: &str, run: impl Fn() -> Result<String, String> + 'static) -> Check {
        Check { name: name.into(), summary: summary.into(), run: Box::new(run) }
    }
}

thread_local! {
    static ON_READY: RefCell<Vec<Box<dyn Fn() -> f64>>> = RefCell::new(Vec::new());
}

/// Runs once the page is ready in a snapshot, before the capture; returns the seconds its work
/// takes (poly-keys plays POLY_KEYS here).
pub fn on_ready(hook: impl Fn() -> f64 + 'static) {
    ON_READY.with(|h| h.borrow_mut().push(Box::new(hook)));
}

/// Handles --check and --snapshot runs (never returning from them); returns for a normal launch.
pub fn run(root: impl Fn() -> gtk::Widget, ready: impl Fn() -> bool, checks: Vec<Check>) {
    let args = arguments();
    if args.iter().any(|a| a == "--check") {
        run_checks(&checks, value_after("--check"));
    }
    if !args.iter().any(|a| a == "--snapshot") {
        return;
    }
    let Some(out) = value_after("--snapshot") else {
        log("usage: --snapshot OUT.png [--size WxH] [--wait SECONDS] [--appearance light|dark]");
        std::process::exit(2);
    };
    let size = value_after("--size").unwrap_or_else(|| "1440x900".into());
    let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1440, 900));
    let wait: f64 = value_after("--wait").and_then(|v| v.parse().ok()).unwrap_or(10.0);
    if gtk::init().is_err() {
        log("poly-verify: no display; run under xvfb-run");
        std::process::exit(1);
    }
    if let Some(look) = value_after("--appearance").or_else(|| env_value("POLY_APPEARANCE")) {
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_application_prefer_dark_theme(look == "dark");
        }
    }
    let window = gtk::Window::builder().default_width(w).default_height(h).decorated(false).build();
    window.set_child(Some(&root()));
    window.present();
    let ready_in_time = pump_until(Instant::now() + Duration::from_secs_f64(wait), &ready);
    if !ready_in_time {
        log(&format!("poly-verify: not ready after {wait}s (--wait); drawing anyway"));
    }
    let busy = ON_READY.with(|h| h.borrow().iter().map(|f| f()).fold(0.0, f64::max));
    pump_until(Instant::now() + Duration::from_secs_f64(busy + 0.6), &|| false);
    match capture(&window, &out) {
        Ok(()) => {
            log(&out);
            std::process::exit(if ready_in_time { 0 } else { 3 });
        }
        Err(e) => {
            log(&format!("snapshot failed: {e}"));
            std::process::exit(1);
        }
    }
}

/// Runs the main loop until `done` or the deadline. True when done.
pub fn pump_until(deadline: Instant, done: &dyn Fn() -> bool) -> bool {
    let context = gtk::glib::MainContext::default();
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        while context.iteration(false) {}
        std::thread::sleep(Duration::from_millis(15));
    }
    done()
}

fn capture(window: &gtk::Window, out: &str) -> Result<(), String> {
    // The window itself, so its background (light or dark) is in the picture.
    let (w, h) = (window.width().max(1), window.height().max(1));
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, w as f64, h as f64);
    let node = snapshot.to_node().ok_or("nothing was drawn")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let texture = renderer.render_texture(&node, Some(&gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32)));
    texture.save_to_png(out).map_err(|e| e.to_string())
}

fn run_checks(checks: &[Check], name: Option<String>) -> ! {
    if name.as_deref() == Some("list") || (name.is_none() && checks.is_empty()) {
        for c in checks {
            log(&format!("{}\t{}", c.name, c.summary));
        }
        if checks.is_empty() {
            log("no checks registered");
        }
        std::process::exit(0);
    }
    let selected: Vec<&Check> = checks.iter().filter(|c| name.as_ref().map_or(true, |n| &c.name == n)).collect();
    if selected.is_empty() {
        let names: Vec<_> = checks.iter().map(|c| c.name.as_str()).collect();
        log(&format!("unknown check {}; available: {}", name.unwrap_or_default(), names.join(", ")));
        std::process::exit(2);
    }
    let mut failed = false;
    for check in selected {
        match (check.run)() {
            Ok(m) => log(&format!("ok {}: {m}", check.name)),
            Err(m) => {
                log(&format!("FAIL {}: {m}", check.name));
                failed = true;
            }
        }
    }
    std::process::exit(if failed { 1 } else { 0 });
}

#[cfg(test)]
mod tests {
    #[test]
    fn open_tokens() {
        let t = super::open::parse("settings tab:plan  item:a:b");
        assert_eq!(t.len(), 3);
        assert_eq!(t[1].value.as_deref(), Some("plan"));
        assert_eq!(t[2].value.as_deref(), Some("a:b"));
        assert_eq!(t[0].value, None);
    }
}
