//! poly-platform for GTK4 (Linux): the services an app needs from the system, behind the same
//! small API on every platform.
//!
//! - `Settings::open("app")` — per-app key/value settings (a GLib key file in
//!   $XDG_CONFIG_HOME/app; a throwaway folder in headless runs). `get`, `set`, `remove`.
//! - `credentials::{save, load, delete}(service, account, …)` — the login keyring through
//!   libsecret's `secret-tool` (package libsecret-tools). Headless runs keep secrets in memory
//!   and never touch the person's keyring.
//! - `browser::open(url)` opens the system browser; `browser::Loopback::start("/callback")`
//!   listens on 127.0.0.1 for an OAuth-style redirect: give `redirect_uri()` to the provider,
//!   open the browser, then `wait(timeout)` returns the callback's query parameters. Headless runs
//!   print "browser: URL" instead of opening anything, so a test can call the loopback itself.

use gtk4 as gtk;
use gtk::glib;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Settings {
    path: PathBuf,
    file: glib::KeyFile,
}

impl Settings {
    pub fn open(app: &str) -> Settings {
        let path = crate::poly_verify::config_dir(app).join("settings.ini");
        let file = glib::KeyFile::new();
        let _ = file.load_from_file(&path, glib::KeyFileFlags::NONE);
        Settings { path, file }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.file.string("settings", key).ok().map(|s| s.to_string())
    }

    pub fn set(&self, key: &str, value: &str) {
        self.file.set_string("settings", key, value);
        let _ = self.file.save_to_file(&self.path);
    }

    pub fn remove(&self, key: &str) {
        let _ = self.file.remove_key("settings", key);
        let _ = self.file.save_to_file(&self.path);
    }
}

pub mod credentials {
    use super::*;

    thread_local! {
        static MEMORY: RefCell<HashMap<(String, String), String>> = RefCell::new(HashMap::new());
    }

    fn tool(args: &[&str], input: Option<&str>) -> Result<String, String> {
        let mut child = Command::new("secret-tool")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("secret-tool: {e} (install libsecret-tools)"))?;
        if let Some(input) = input {
            child.stdin.take().unwrap().write_all(input.as_bytes()).map_err(|e| e.to_string())?;
        }
        drop(child.stdin.take());
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn save(service: &str, account: &str, secret: &str) -> Result<(), String> {
        if crate::poly_verify::headless() {
            MEMORY.with(|m| m.borrow_mut().insert((service.into(), account.into()), secret.into()));
            return Ok(());
        }
        let label = format!("{service} ({account})");
        tool(&["store", "--label", &label, "service", service, "account", account], Some(secret)).map(|_| ())
    }

    pub fn load(service: &str, account: &str) -> Result<Option<String>, String> {
        if crate::poly_verify::headless() {
            return Ok(MEMORY.with(|m| m.borrow().get(&(service.into(), account.into())).cloned()));
        }
        match tool(&["lookup", "service", service, "account", account], None) {
            Ok(s) if s.is_empty() => Ok(None),
            Ok(s) => Ok(Some(s)),
            // secret-tool exits 1 with no output when nothing is stored.
            Err(e) if e.is_empty() => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn delete(service: &str, account: &str) -> Result<(), String> {
        if crate::poly_verify::headless() {
            MEMORY.with(|m| m.borrow_mut().remove(&(service.into(), account.into())));
            return Ok(());
        }
        match tool(&["clear", "service", service, "account", account], None) {
            Err(e) if !e.is_empty() => Err(e),
            _ => Ok(()),
        }
    }
}

pub mod browser {
    use super::*;

    /// Opens a URL in the system browser (headless runs print it instead).
    pub fn open(url: &str) -> Result<(), String> {
        if crate::poly_verify::headless() {
            crate::poly_verify::log(&format!("browser: {url}"));
            return Ok(());
        }
        gtk::gio::AppInfo::launch_default_for_uri(url, None::<&gtk::gio::AppLaunchContext>).map_err(|e| e.to_string())
    }

    /// A one-shot HTTP listener on 127.0.0.1 for a browser redirect.
    pub struct Loopback {
        listener: TcpListener,
        path: String,
    }

    impl Loopback {
        pub fn start(path: &str) -> Result<Loopback, String> {
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            Ok(Loopback { listener, path: path.to_string() })
        }

        pub fn redirect_uri(&self) -> String {
            let port = self.listener.local_addr().map(|a| a.port()).unwrap_or(0);
            format!("http://127.0.0.1:{port}{}", self.path)
        }

        /// Waits for the redirect and returns its query parameters (blocking: call it from a
        /// thread, or with a short timeout from a main-loop timer).
        pub fn wait(&self, timeout: Duration) -> Result<BTreeMap<String, String>, String> {
            let deadline = Instant::now() + timeout;
            self.listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            loop {
                match self.listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut buf = [0u8; 8192];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buf[..n]);
                        let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
                        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                        let ok = path == self.path;
                        let body = if ok { "You can close this window and go back to the app." } else { "Not found" };
                        let _ = write!(
                            stream,
                            "HTTP/1.1 {}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            if ok { "200 OK" } else { "404 Not Found" },
                            body.len()
                        );
                        if ok {
                            return Ok(parse_query(query));
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() > deadline {
                            return Err("timed out waiting for the browser".into());
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
    }

    /// `a=1&b=x%20y` as a map, percent-decoded.
    pub fn parse_query(query: &str) -> BTreeMap<String, String> {
        query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                (decode(k), decode(v))
            })
            .collect()
    }

    fn decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'+' => out.push(b' '),
                b'%' if i + 2 < bytes.len() => {
                    match std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        Some(b) => {
                            out.push(b);
                            i += 2;
                        }
                        None => out.push(b'%'),
                    }
                }
                b => out.push(b),
            }
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::browser::*;
    use std::io::{Read, Write};

    #[test]
    fn loopback_returns_the_callback_query() {
        let lb = Loopback::start("/callback").unwrap();
        let uri = lb.redirect_uri();
        let addr = uri.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let client = std::thread::spawn(move || {
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            write!(s, "GET /callback?code=a%20b&state=x+y HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
            let mut answer = String::new();
            let _ = s.read_to_string(&mut answer);
            answer
        });
        let query = lb.wait(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(query["code"], "a b");
        assert_eq!(query["state"], "x y");
        assert!(client.join().unwrap().starts_with("HTTP/1.1 200 OK"));
    }
}
