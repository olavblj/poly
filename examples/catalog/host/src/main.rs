use postgres::{Client, NoTls};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, error::Error, fs, path::Path, time::Duration};
use tiny_http::{Header, Method, Request, Response, Server};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS bookmarks (catalog_id TEXT PRIMARY KEY, saved_title TEXT NOT NULL)";
#[derive(Serialize, Deserialize)]
struct Bookmark {
    catalog_id: String,
    saved_title: String,
}
trait BookmarkStore {
    fn save(&mut self, entry: &Bookmark) -> Result<()>;
    fn list(&mut self) -> Result<Vec<Bookmark>>;
}
struct Sqlite(Connection);
struct Pg(Client);
impl BookmarkStore for Sqlite {
    fn save(&mut self, e: &Bookmark) -> Result<()> {
        self.0.execute("INSERT INTO bookmarks VALUES (?1, ?2) ON CONFLICT(catalog_id) DO UPDATE SET saved_title=excluded.saved_title", (&e.catalog_id,&e.saved_title))?;
        Ok(())
    }
    fn list(&mut self) -> Result<Vec<Bookmark>> {
        let mut q = self
            .0
            .prepare("SELECT catalog_id,saved_title FROM bookmarks ORDER BY catalog_id")?;
        let rows = q.query_map([], |r| {
            Ok(Bookmark {
                catalog_id: r.get(0)?,
                saved_title: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
impl BookmarkStore for Pg {
    fn save(&mut self, e: &Bookmark) -> Result<()> {
        self.0.execute("INSERT INTO bookmarks VALUES ($1,$2) ON CONFLICT(catalog_id) DO UPDATE SET saved_title=excluded.saved_title",&[&e.catalog_id,&e.saved_title])?;
        Ok(())
    }
    fn list(&mut self) -> Result<Vec<Bookmark>> {
        Ok(self
            .0
            .query(
                "SELECT catalog_id,saved_title FROM bookmarks ORDER BY catalog_id",
                &[],
            )?
            .into_iter()
            .map(|r| Bookmark {
                catalog_id: r.get(0),
                saved_title: r.get(1),
            })
            .collect())
    }
}
trait CatalogReader {
    fn title(&self, id: &str) -> Result<String>;
}
struct Catalog {
    base: String,
    agent: ureq::Agent,
}
#[derive(Deserialize)]
struct CatalogItem {
    id: String,
    title: String,
}
impl CatalogReader for Catalog {
    fn title(&self, id: &str) -> Result<String> {
        let item: CatalogItem = self
            .agent
            .get(&format!("{}/items/{id}", self.base))
            .call()?
            .into_json()?;
        if item.id != id || item.title.is_empty() {
            return Err("invalid catalog response".into());
        }
        Ok(item.title)
    }
}
struct Workspace {
    store: Box<dyn BookmarkStore>,
    catalog: Box<dyn CatalogReader>,
}
impl Workspace {
    fn bookmark(&mut self, id: &str) -> Result<()> {
        if id.is_empty()
            || id.len() > 80
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("invalid catalog ID".into());
        }
        let saved_title = self.catalog.title(id)?;
        self.store.save(&Bookmark {
            catalog_id: id.to_owned(),
            saved_title,
        })
    }
}
#[derive(Deserialize)]
struct Profile {
    target: String,
    host: String,
    bindings: BTreeMap<String, String>,
}
fn connect(profile: &Profile) -> Result<Workspace> {
    if profile.bindings.get("catalog").map(String::as_str) != Some("http-catalog") {
        return Err("unsupported catalog binding".into());
    }
    let store: Box<dyn BookmarkStore> = match (
        profile.host.as_str(),
        profile.bindings.get("bookmarks").map(String::as_str),
    ) {
        ("desktop", Some("sqlite")) => {
            let c = Connection::open(env::var("POLY_SQLITE")?)?;
            c.busy_timeout(Duration::from_secs(5))?;
            c.execute_batch(SCHEMA)?;
            Box::new(Sqlite(c))
        }
        ("server", Some("postgres")) => {
            let mut c = Client::connect(&env::var("DATABASE_URL")?, NoTls)?;
            c.batch_execute(SCHEMA)?;
            Box::new(Pg(c))
        }
        _ => return Err("unsupported bookmarks binding".into()),
    };
    let base = env::var("CATALOG_URL")?.trim_end_matches('/').to_string();
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .build();
    Ok(Workspace {
        store,
        catalog: Box::new(Catalog { base, agent }),
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    id: String,
}

fn respond(mut request: Request, ws: &mut Workspace, html: &str) -> Result<()> {
    let (status, kind, body) = match (request.method().clone(), request.url()) {
        (Method::Get, "/") => (200, "text/html; charset=utf-8", html.to_owned()),
        (Method::Get, "/bookmarks") => (
            200,
            "application/json",
            serde_json::to_string(&ws.store.list()?)?,
        ),
        (Method::Post, "/bookmarks") => {
            let json = request.headers().iter().any(|h| {
                h.field.equiv("Content-Type")
                    && h.value.as_str().split(';').next() == Some("application/json")
            });
            if !json {
                (415, "text/plain", "expected application/json".into())
            } else if request.body_length().is_none_or(|n| n > 1024) {
                (413, "text/plain", "invalid body size".into())
            } else {
                match serde_json::from_reader::<_, Save>(request.as_reader()) {
                    Ok(input) => match ws.bookmark(&input.id) {
                        Ok(()) => (201, "application/json", "{}".into()),
                        Err(e) => {
                            eprintln!("{e}");
                            (422, "text/plain", "could not save catalog entry".into())
                        }
                    },
                    Err(_) => (400, "text/plain", "invalid request".into()),
                }
            }
        }
        _ => (404, "text/plain", "missing route".into()),
    };
    request.respond(
        Response::from_string(body)
            .with_status_code(status)
            .with_header(Header::from_bytes("Content-Type", kind).unwrap()),
    )?;
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [path, op, rest @ ..] = args.as_slice() else {
        return Err("usage: catalog-host PROFILE list|save ID|serve".into());
    };
    let profile: Profile = serde_json::from_slice(&fs::read(path)?)?;
    let mut ws = connect(&profile)?;
    match (op.as_str(), rest) {
        ("list", []) => println!("{}", serde_json::to_string(&ws.store.list()?)?),
        ("save", [id]) => ws.bookmark(id)?,
        ("serve", []) if profile.target == "web" => {
            let html =
                fs::read_to_string(Path::new(path).with_file_name("bookmarks").join("web.html"))?;
            let port: u16 = env::var("PORT").unwrap_or_else(|_| "8080".into()).parse()?;
            let server = Server::http(("127.0.0.1", port)).map_err(|e| e.to_string())?;
            println!("http://{}", server.server_addr());
            for req in server.incoming_requests() {
                if let Err(e) = respond(req, &mut ws, &html) {
                    eprintln!("{e}");
                }
            }
        }
        _ => return Err("unknown operation for this profile".into()),
    }
    Ok(())
}
