use crate::model::*;
use anyhow::{bail, Context, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, Connection, DatabaseName, OpenFlags, OptionalExtension};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
const FIELDS:&str="source,key,url,title,game,page,method,platform,author,added,released,version,pushed,slug,extra";

fn app_data_root() -> PathBuf {
    // Match the Python Windows app's APPDATA lookup (including redirected folders).
    #[cfg(windows)]
    if let Some(path) = std::env::var_os("APPDATA") {
        return PathBuf::from(path);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn portable_dir(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    parent.join("portable.flag").is_file().then(|| parent.join("Quiver-Scout-data"))
}

fn current_portable_dir() -> Option<PathBuf> {
    if std::env::var_os("QUIVER_SCOUT_HOME").is_some() {
        return None;
    }
    portable_dir(&std::env::current_exe().ok()?)
}

pub fn default_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("QUIVER_SCOUT_HOME") {
        return PathBuf::from(p);
    }
    current_portable_dir().unwrap_or_else(|| app_data_root().join(
        if option_env!("QUIVER_SCOUT_CHANNEL") == Some("stable") { "quiver-scout-rust" }
        else { "quiver-scout-testing" }
    ))
}

// Seed a new portable directory once, using an SQLite online backup rather than
// copying a possibly incomplete main database while WAL data is outstanding.
pub fn import_portable_data(target: &Path, legacy: &Path) -> Result<()> {
    if target.exists() || !legacy.is_dir() {
        return Ok(());
    }
    let parent = target.parent().context("Data folder has no parent")?;
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let db = legacy.join("scout.db");
    if db.exists() {
        let source = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        source.busy_timeout(Duration::from_secs(5))?;
        source.backup(DatabaseName::Main, stage.path().join("scout.db"), None)?;
    }
    for name in ["settings.json", "decisions.json", "taken-down.json", "tokens.json",
        "snapshot.json", "seen.json", "blacklist.json", "cache/playported.json", "cache/unbaked.json"] {
        let source = legacy.join(name);
        if source.is_file() {
            let destination = stage.path().join(name);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::copy(source, destination)?;
        }
    }
    // Keep custom shared lists private to the preview; never write into the
    // original/shared files when testing the new client.
    let settings_file = stage.path().join("settings.json");
    if settings_file.exists() {
        let mut settings = read_json(&settings_file)?;
        if !settings.is_object() {
            bail!("Legacy settings.json is not a JSON object");
        }
        for (key, name) in [("decisions_path", "decisions.json"), ("taken_down_path", "taken-down.json"), ("blacklist_path", "blacklist.json")] {
            let configured = s(&settings[key]);
            if !configured.is_empty() {
                let source = legacy.join(configured);
                if source.is_file() {
                    fs::copy(source, stage.path().join(name))?;
                }
                settings[key] = json!("");
            }
        }
        write_json(&settings_file, &settings)?;
    }
    let staged = Store::open(stage.path().to_path_buf())?;
    let check: String = staged.conn()?.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    if check != "ok" {
        bail!("Legacy data failed SQLite quick_check: {check}");
    }
    // A failed migration leaves neither a partial data directory nor an
    // updated source. Never replace an existing portable data directory.
    if target.exists() {
        bail!("Portable data appeared during migration; restart to use it");
    }
    fs::rename(stage.path(), target)?;
    Ok(())
}

pub fn read_json(path: &Path) -> Result<Value> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("Invalid JSON in {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}
pub fn write_json(path: &Path, v: &Value) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut tmp, v)?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub fn merge_objects(target: &mut Value, incoming: &Value) {
    if let (Some(t), Some(i)) = (target.as_object_mut(), incoming.as_object()) {
        for (k, v) in i {
            if v.is_object() && t.get(k).is_some_and(Value::is_object) {
                merge_objects(t.get_mut(k).unwrap(), v)
            } else {
                t.insert(k.clone(), v.clone());
            }
        }
    }
}
#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
}
impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        if !dir.exists()
            && std::env::var_os("QUIVER_SCOUT_HOME").is_none()
            && (current_portable_dir().as_ref() == Some(&dir)
                || (option_env!("QUIVER_SCOUT_CHANNEL") == Some("stable") && dir == default_dir()))
        {
            let root = app_data_root();
            let legacy = root.join("quiver-scout");
            let installed = root.join("quiver-scout-rust");
            let source = if installed.is_dir() && installed != dir { installed }
                else if legacy.is_dir() { legacy } else { root.join("quiver-scout-testing") };
            import_portable_data(&dir, &source)
                .with_context(|| format!("Could not migrate data from {} to {}", source.display(), dir.display()))?;
        }
        fs::create_dir_all(&dir)?;
        let new = !dir.join("scout.db").exists();
        let me = Self { dir };
        me.conn()?
            .execute_batch(include_str!("../assets/schema.sql"))?;
        if new {
            me.migrate()?
        }
        Ok(me)
    }
    pub fn conn(&self) -> Result<Connection> {
        let c = Connection::open(self.dir.join("scout.db"))?;
        c.busy_timeout(Duration::from_secs(5))?;
        Ok(c)
    }
    pub fn settings(&self) -> Result<Value> {
        let mut d: Value = serde_json::from_str(include_str!("../assets/defaults.json"))?;
        merge_objects(&mut d, &read_json(&self.dir.join("settings.json"))?);
        Ok(d)
    }
    pub fn save_settings(&self, settings: &Value) -> Result<()> {
        let mut v = self.settings()?;
        let old = self.path("decisions")?;
        merge_objects(&mut v, settings);
        let path = if s(&v["decisions_path"]).is_empty() {
            self.dir.join("decisions.json")
        } else {
            PathBuf::from(s(&v["decisions_path"]))
        };
        if old != path && !path.exists() && old.exists() {
            write_json(&path, &read_json(&old)?)?;
        }
        write_json(&self.dir.join("settings.json"), &v)
    }
    pub fn path(&self, kind: &str) -> Result<PathBuf> {
        let (key, file) = match kind {
            "decisions" => ("decisions_path", "decisions.json"),
            "taken-down" => ("taken_down_path", "taken-down.json"),
            _ => bail!("Invalid shared data kind"),
        };
        let v = self.settings()?;
        Ok(if s(&v[key]).is_empty() {
            self.dir.join(file)
        } else {
            PathBuf::from(s(&v[key]))
        })
    }
    pub fn entries(&self, kind: &str) -> Result<Entries> {
        let p = self.path(kind)?;
        let field = if kind == "decisions" {
            "decisions"
        } else {
            "links"
        };
        let raw = read_json(&p)?;
        Ok(obj(&raw[field]).into_iter().collect())
    }
    pub fn save_entries(&self, kind: &str, values: &Entries) -> Result<()> {
        let field = if kind == "decisions" {
            "decisions"
        } else {
            "links"
        };
        write_json(&self.path(kind)?, &json!({"version":1,(field):values}))
    }
    pub fn import(&self, path: &Path) -> Result<Value> {
        let raw = read_json(path)?;
        let (kind, vals) = if raw["decisions"].is_object() {
            ("decisions", obj(&raw["decisions"]))
        } else if raw["links"].is_object() {
            ("taken-down", obj(&raw["links"]))
        } else if raw
            .as_object()
            .is_some_and(|m| !m.is_empty() && m.values().all(|v| v.get("url").is_some()))
        {
            (
                "decisions",
                obj(&raw)
                    .into_iter()
                    .map(|(k, mut v)| {
                        v["list"] = json!("blacklist");
                        v["note"] = v["reason"].clone();
                        v.as_object_mut().unwrap().remove("reason");
                        (k, v)
                    })
                    .collect(),
            )
        } else {
            bail!("Not a decisions or taken-down list")
        };
        let mut entries = self.entries(kind)?;
        let (mut added, mut updated, mut kept) = (0, 0, 0);
        for (k, v) in vals {
            let date = if kind == "decisions" {
                "date"
            } else {
                "checked"
            };
            if kind == "decisions" && !["waiting", "blacklist", "linked"].contains(&s(&v["list"])) {
                continue;
            }
            if kind == "taken-down"
                && !["gone", "blocked", "disabled", "unreachable", "moved"]
                    .contains(&s(&v["status"]))
            {
                continue;
            }
            match entries.get(&k) {
                None => {
                    entries.insert(k, v);
                    added += 1
                }
                Some(old) if s(&v[date]) > s(&old[date]) => {
                    entries.insert(k, v);
                    updated += 1
                }
                _ => kept += 1,
            }
        }
        if added + updated > 0 {
            self.save_entries(kind, &entries)?
        }
        Ok(json!({"kind":kind,"added":added,"updated":updated,"kept":kept}))
    }
    pub fn tokens(&self) -> Result<Value> {
        let mut v = read_json(&self.dir.join("tokens.json"))?;
        for site in ["github", "gitlab"] {
            if s(&v[site]).is_empty() {
                v[site] = json!(
                    std::env::var(format!("{}_TOKEN", site.to_uppercase())).unwrap_or_default()
                )
            }
        }
        Ok(v)
    }
    pub fn save_tokens(&self, patch: &Value) -> Result<()> {
        let mut v = read_json(&self.dir.join("tokens.json"))?;
        for k in ["github", "gitlab"] {
            if let Some(x) = patch.get(k) {
                v[k] = json!(s(x).trim())
            }
        }
        let p = self.dir.join("tokens.json");
        write_json(&p, &v)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(p, fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
    pub fn items(&self) -> Result<Vec<Item>> {
        let c = self.conn()?;
        let mut stmt = c.prepare(&format!("SELECT {FIELDS} FROM items"))?;
        let rows = stmt.query_map([], |r| {
            let read = |i| r.get::<_, Option<String>>(i).map(|v| v.unwrap_or_default());
            let ex = read(14)?;
            Ok(Item {
                source: read(0)?,
                key: read(1)?,
                url: read(2)?,
                title: read(3)?,
                game: read(4)?,
                page: read(5)?,
                method: read(6)?,
                platform: read(7)?,
                author: read(8)?,
                added: read(9)?,
                released: read(10)?,
                version: read(11)?,
                pushed: read(12)?,
                slug: read(13)?,
                extra: serde_json::from_str(&ex).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn replace_items(&self, source: &str, items: &[Item]) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        tx.execute("DELETE FROM items WHERE source=?1", [source])?;
        {
            let mut q = tx.prepare(&format!(
                "INSERT INTO items ({FIELDS}) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"
            ))?;
            for i in items.iter().filter(|i| !i.key.is_empty()) {
                q.execute(params![
                    i.source,
                    i.key,
                    i.url,
                    i.title,
                    i.game,
                    i.page,
                    i.method,
                    i.platform,
                    i.author,
                    i.added,
                    i.released,
                    i.version,
                    i.pushed,
                    i.slug,
                    serde_json::to_string(&i.extra)?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn pages(&self, source: &str) -> Result<Entries> {
        let c = self.conn()?;
        let mut q = c.prepare("SELECT url,version,data FROM pages WHERE source=?1")?;
        let rows=q.query_map([source],|r|{
        let url:String=r.get(0)?;let version:Option<String>=r.get(1)?;let data:Option<String>=r.get(2)?;Ok((url,json!({"version":version,"data":data.and_then(|x|serde_json::from_str::<Value>(&x).ok())})))
    })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn save_pages(&self, source: &str, pages: &Entries) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        tx.execute("DELETE FROM pages WHERE source=?1", [source])?;
        {
            let mut q = tx.prepare("INSERT INTO pages VALUES (?,?,?,?)")?;
            for (k, v) in pages {
                q.execute(params![
                    source,
                    k,
                    s(&v["version"]),
                    serde_json::to_string(&v["data"])?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn http(&self, url: &str) -> Result<Option<(String, String, Vec<u8>)>> {
        let c = self.conn()?;
        let r = c
            .query_row(
                "SELECT etag,last_modified,body FROM http_cache WHERE url=?1",
                [url],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        r.get::<_, Vec<u8>>(2)?,
                    ))
                },
            )
            .optional()?;
        if let Some((e, m, b)) = r {
            let mut out = Vec::new();
            ZlibDecoder::new(&b[..])
                .take(128 * 1024 * 1024)
                .read_to_end(&mut out)?;
            Ok(Some((e, m, out)))
        } else {
            Ok(None)
        }
    }
    pub fn save_http(&self, url: &str, etag: &str, modified: &str, body: &[u8]) -> Result<()> {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(body)?;
        self.conn()?.execute(
            "INSERT OR REPLACE INTO http_cache VALUES (?,?,?,?,?)",
            params![url, etag, modified, z.finish()?, now()],
        )?;
        Ok(())
    }
    pub fn links(&self) -> Result<Entries> {
        let c = self.conn()?;
        let mut q = c.prepare("SELECT key,data FROM links")?;
        let rows = q.query_map([], |r| {
            let x: String = r.get(1)?;
            Ok((r.get(0)?, serde_json::from_str(&x).unwrap_or(Value::Null)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn link_states(&self) -> Result<Entries> {
        let mut m = self.links()?;
        for (k, v) in self.entries("taken-down")? {
            if m.get(&k)
                .is_none_or(|old| s(&v["checked"]) > s(&old["checked"]))
            {
                m.insert(k, v);
            }
        }
        Ok(m)
    }
    pub fn save_links(&self, values: &Entries) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        for (k, v) in values {
            tx.execute(
                "INSERT OR REPLACE INTO links VALUES (?,?)",
                params![k, serde_json::to_string(v)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn seen(&self) -> Result<std::collections::BTreeMap<String, String>> {
        let c = self.conn()?;
        let mut q = c.prepare("SELECT key,first_seen FROM seen")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_seen(&self, values: &std::collections::BTreeMap<String, String>) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        for (k, v) in values {
            tx.execute("INSERT OR IGNORE INTO seen VALUES (?,?)", params![k, v])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn meta(&self, key: &str) -> Result<Value> {
        let c = self.conn()?;
        let result = c
            .query_row("SELECT v FROM meta WHERE k=?1", [key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        Ok(result
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or(json!({})))
    }
    pub fn set_meta(&self, key: &str, v: &Value) -> Result<()> {
        self.conn()?.execute(
            "INSERT OR REPLACE INTO meta VALUES (?,?)",
            params![key, serde_json::to_string(v)?],
        )?;
        Ok(())
    }
    fn migrate(&self) -> Result<()> {
        let snap = read_json(&self.dir.join("snapshot.json"))?;
        let mut groups = std::collections::BTreeMap::<String, Vec<Item>>::new();
        for v in arr(&snap["items"]) {
            if let Ok(i) = serde_json::from_value::<Item>(v.clone()) {
                groups.entry(i.source.clone()).or_default().push(i);
            }
        }
        for (k, v) in groups {
            self.replace_items(&k, &v)?
        }
        if snap.get("items").is_some() {
            self.set_meta("refresh",&json!({"refreshed_at":snap["refreshed_at"],"previous_refresh":snap["previous_refresh"],"errors":snap["errors"]}))?;
        }
        let seen = read_json(&self.dir.join("seen.json"))?;
        self.add_seen(&obj(&seen).into_iter().map(|(k, v)| (k, strv(&v))).collect())?;
        for (site, version, data) in [
            ("playported", "lastmod", "port"),
            ("unbaked", "last_push", "record"),
        ] {
            let p = read_json(&self.dir.join("cache").join(format!("{site}.json")))?;
            self.save_pages(
                site,
                &obj(&p)
                    .into_iter()
                    .map(|(k, v)| (k, json!({"version":v[version],"data":v[data]})))
                    .collect(),
            )?
        }
        if !self.path("decisions")?.exists() {
            let settings = self.settings()?;
            let old = if !s(&settings["blacklist_path"]).is_empty() {
                PathBuf::from(s(&settings["blacklist_path"]))
            } else {
                self.dir.join("blacklist.json")
            };
            if old.exists() {
                self.import(&old)?;
            }
        }
        Ok(())
    }
}
