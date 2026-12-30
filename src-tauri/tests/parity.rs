use quiver_scout::{engine, links, model::*, net::Context, sources, store::Store, twitter};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Arc};
fn fixture(name: &str) -> String {
    fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures")
            .join(name),
    )
    .unwrap()
}
fn j(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap()
}
fn golden() -> Value {
    serde_json::from_str(include_str!("source-parity.json")).unwrap()
}
#[test]
fn urls_and_names() {
    for raw in [
        "https://github.com/Owner/Repo",
        "http://www.github.com/owner/repo/",
        "github.com/owner/repo.git",
        "https://github.com/owner/repo/releases/tag/v1.0",
        "https://github.com/owner/repo/tree/main/src",
        "https://raw.githubusercontent.com/owner/repo/HEAD/README.md",
    ] {
        assert_eq!(canonical(raw).unwrap().0, "github.com/owner/repo");
    }
    assert_eq!(
        canonical("https://gitlab.com/group/sub/proj/-/releases")
            .unwrap()
            .0,
        "gitlab.com/group/sub/proj"
    );
    assert!(aliases("owner.github.io/repo").contains("github.com/owner/repo"));
    assert_eq!(
        named("platforms", "ps1, PlayStation, n64"),
        "PlayStation, Nintendo 64"
    );
    assert_eq!(named("methods", "Recompilation"), "Recomp");
    assert_eq!(day(&json!(1792434254000i64)), "2026-10-19");
}
#[test]
fn recomp_parity() {
    assert_eq!(
        json!(sources::recomp(
            &j("recomplauncher_pc.json"),
            &json!({"zelda64recomp":{"score":99,"n":98}})
        )),
        golden()["recomp"]
    )
}
#[test]
fn buddy_parity() {
    assert_eq!(
        json!(sources::buddy(&j("decompbuddy_catalog.json"))),
        golden()["buddy"]
    )
}
#[test]
fn unbaked_parity() {
    assert_eq!(
        json!(sources::unbaked_additions(&j("unbaked_additions.json"))),
        golden()["unbaked"]
    )
}
#[test]
fn port_parity() {
    let g = golden();
    assert_eq!(
        sources::parse_port(
            "https://playported.com/ports/2177-robox/",
            &fixture("playported_port.html")
        ),
        g["port"]
    );
    assert_eq!(
        sources::parse_port(
            "https://playported.com/ports/1-x/",
            &fixture("playported_port_site.html")
        ),
        g["port_site"]
    );
    assert_eq!(
        json!(sources::sitemap(
            &fixture("playported_sitemap.xml"),
            "playported"
        )),
        g["port_sitemap"]
    )
}
#[test]
fn clone_parity() {
    let g = golden();
    assert_eq!(
        sources::parse_clone(
            "https://clonedgames.com/eduke32/",
            &fixture("clonedgames_eduke32.html")
        ),
        g["clone_eduke"]
    );
    assert_eq!(
        sources::parse_clone(
            "https://clonedgames.com/redriver2/",
            &fixture("clonedgames_redriver2.html")
        ),
        g["clone_redriver"]
    )
}
#[test]
fn osgame_parity() {
    assert_eq!(
        json!(sources::osgame(&fixture("osgameclones.html"))),
        golden()["osgame"]
    )
}
#[test]
fn trilarion_parity() {
    assert_eq!(
        json!(sources::trilarion("D", &fixture("trilarion_D.html"))),
        golden()["trilarion"]
    )
}
#[test]
fn twitter_parity() {
    let posts = arr(&j("fxtwitter_statuses.json")["results"])
        .iter()
        .map(|v| twitter::parse_post(v, ""))
        .collect::<Vec<_>>();
    assert_eq!(json!(posts), golden()["twitter"]);
    assert_eq!(
        twitter::handle("https://x.com/TheEmporium83/status/1").unwrap(),
        "TheEmporium83"
    )
}
fn item(source: &str, url: &str, title: &str) -> Item {
    let mut i = Item::new(source, url);
    i.title = title.into();
    i
}
#[test]
fn merge_and_decisions() {
    let temp = tempfile::tempdir().unwrap();
    let st = Store::open(temp.path().into()).unwrap();
    let mut quiver = item("quiver", "https://github.com/a/zelda", "Zelda Recomp");
    quiver.slug = "zelda".into();
    quiver.game = "Majora's Mask".into();
    st.replace_items("quiver", &[quiver]).unwrap();
    let mut u = item("unbaked", "github.com/x/new-thing", "New Thing");
    u.added = "2026-11-01".into();
    u.pushed = "2026-11-10".into();
    let mut d = item("decompbuddy", "github.com/x/new-thing", "nt");
    d.added = "2026-10-01".into();
    d.released = "2026-11-05".into();
    d.version = "v1".into();
    let mut p = item(
        "playported",
        "https://github.com/x/new-thing/releases",
        "New Thing",
    );
    p.game = "Majora's Mask".into();
    st.replace_items("unbaked", &[u]).unwrap();
    st.replace_items("decompbuddy", &[d]).unwrap();
    st.replace_items("playported", &[p]).unwrap();
    st.replace_items(
        "recomplauncher",
        &[item(
            "recomplauncher",
            "https://github.com/A/Zelda",
            "Zelda 64",
        )],
    )
    .unwrap();
    let (rows, _, _) = engine::compare(&st).unwrap();
    let i = rows.iter().find(|c| c.tab() == "missing").unwrap();
    assert_eq!(
        (&i.added, &i.released, &i.version, &i.pushed),
        (
            &"2026-10-01".into(),
            &"2026-11-05".into(),
            &"v1".into(),
            &"2026-11-10".into()
        )
    );
    assert_eq!(i.sources, ["decompbuddy", "unbaked", "playported"]);
    assert_eq!(i.same_game[0].slug, "zelda");
    engine::decision(
        &st,
        &json!({"keys":[i.key],"kind":"waiting","reason":"release","note":"no build"}),
    )
    .unwrap();
    assert_eq!(
        engine::compare(&st)
            .unwrap()
            .0
            .iter()
            .find(|i| i.tab() == "waiting")
            .unwrap()
            .decision
            .as_ref()
            .unwrap()["note"],
        "no build"
    );
    engine::decision(
        &st,
        &json!({"keys":[i.key],"kind":"linked","app_slug":"zelda"}),
    )
    .unwrap();
    assert_eq!(
        engine::compare(&st)
            .unwrap()
            .0
            .iter()
            .find(|i| i.tab() == "linked")
            .unwrap()
            .linked_app
            .as_ref()
            .unwrap()
            .slug,
        "zelda"
    );
    st.replace_items("decompbuddy", &[]).unwrap();
    st.replace_items("unbaked", &[]).unwrap();
    st.replace_items("playported", &[]).unwrap();
    assert!(engine::compare(&st)
        .unwrap()
        .0
        .iter()
        .any(|i| i.tab() == "linked"));
}
#[test]
fn legacy_database_and_shared_decisions() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    fs::write(p.join("blacklist.json"),r#"{"github.com/a/b":{"url":"https://github.com/a/b","title":"B","reason":"old note","date":"2026-01-01"}}"#).unwrap();
    fs::write(p.join("seen.json"), r#"{"github.com/a/b":"initial"}"#).unwrap();
    let st = Store::open(p.into()).unwrap();
    assert_eq!(
        st.entries("decisions").unwrap()["github.com/a/b"]["note"],
        "old note"
    );
    assert_eq!(st.seen().unwrap()["github.com/a/b"], "initial");
    let second = Store::open(p.into()).unwrap();
    let mut entries = second.entries("decisions").unwrap();
    entries.insert(
        "github.com/c/d".into(),
        json!({"list":"waiting","url":"https://github.com/c/d","date":"2026-01-01"}),
    );
    second.save_entries("decisions", &entries).unwrap();
    assert_eq!(st.entries("decisions").unwrap().len(), 2);
    let incoming = p.join("incoming.json");
    fs::write(&incoming,r#"{"version":1,"decisions":{"github.com/a/b":{"list":"waiting","url":"https://github.com/a/b","date":"2026-02-01"}}}"#).unwrap();
    assert_eq!(st.import(&incoming).unwrap()["updated"], 1);
    st.save_http("https://example.invalid", "tag", "last", b"body")
        .unwrap();
    assert_eq!(
        st.http("https://example.invalid").unwrap().unwrap().2,
        b"body"
    );
}
#[test]
fn down_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let st = Store::open(dir.path().into()).unwrap();
    st.replace_items(
        "playported",
        &[
            item("playported", "https://github.com/old/name", "Old"),
            item("playported", "https://github.com/gone/repo", "Gone"),
        ],
    )
    .unwrap();
    st.replace_items(
        "quiver",
        &[item("quiver", "https://github.com/new/name", "New")],
    )
    .unwrap();
    st.save_links(&[("github.com/old/name".into(),json!({"status":"moved","moved_to":"https://github.com/new/name","checked":"2026-12-01"})),("github.com/gone/repo".into(),json!({"status":"gone","checked":"2026-12-01"}))].into()).unwrap();
    let r = engine::compare(&st).unwrap().0;
    assert!(r
        .iter()
        .any(|c| c.key == "github.com/old/name" && !c.in_quiver.is_empty()));
    assert!(r
        .iter()
        .any(|c| c.key == "github.com/gone/repo" && c.tab() == "taken"));
    assert_eq!(
        links::merge(
            &json!({"status":"suspect","checked":"2026-12-01"}),
            json!({"status":"suspect"}),
            "2026-12-02"
        )["status"],
        "unreachable"
    );
    assert_eq!(
        links::merge(
            &json!({"status":"suspect","checked":"2026-12-02"}),
            json!({"status":"suspect"}),
            "2026-12-02"
        )["status"],
        "suspect"
    );
}
#[test]
fn conditional_http_cache() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for n in 0..2 {
            let (mut sock, _) = listener.accept().unwrap();
            let mut data = [0; 4096];
            let len = sock.read(&mut data).unwrap();
            let headers = String::from_utf8_lossy(&data[..len]).to_lowercase();
            if n == 0 {
                sock.write_all(b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbody").unwrap()
            } else {
                assert!(headers.contains("if-none-match: \"v1\""));
                sock.write_all(b"HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n")
                    .unwrap()
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let st = Store::open(dir.path().into()).unwrap();
    let ctx = Context::new(st, false, Arc::new(|_, _, _| {})).unwrap();
    assert_eq!(ctx.text(&url, true).unwrap(), "body");
    assert_eq!(ctx.text(&url, true).unwrap(), "body");
    server.join().unwrap();
}
#[test]
fn scale_snapshot_and_first_seen() {
    let dir = tempfile::tempdir().unwrap();
    let st = Store::open(dir.path().into()).unwrap();
    let projects = (0..20_000)
        .map(|n| {
            let mut i = item(
                "playported",
                &format!("https://github.com/fixture/game-{n}"),
                &format!("Fixture game {n}"),
            );
            i.platform = "ps2".into();
            i.game = format!("Game {n}");
            i
        })
        .collect::<Vec<_>>();
    let quiver = (0..2_000)
        .map(|n| {
            let mut i = item(
                "quiver",
                &format!("https://github.com/fixture/game-{n}"),
                &format!("Fixture game {n}"),
            );
            i.slug = format!("game-{n}");
            i.game = format!("Game {n}");
            i
        })
        .collect::<Vec<_>>();
    st.replace_items("playported", &projects).unwrap();
    st.replace_items("quiver", &quiver).unwrap();
    st.set_meta("refresh", &json!({"refreshed_at":"2026-12-30 04:00"}))
        .unwrap();
    st.add_seen(
        &[(
            "github.com/fixture/game-19999".into(),
            "2026-12-30 04:00".into(),
        )]
        .into(),
    )
    .unwrap();
    let start = std::time::Instant::now();
    let snapshot = engine::snapshot(&st).unwrap();
    let rows = arr(&snapshot["rows"]);
    assert_eq!(rows.len(), 20_000);
    assert_eq!(
        rows.iter().filter(|v| v["tab"] == "missing").count(),
        18_000
    );
    assert_eq!(rows.iter().filter(|v| v["is_new"] == true).count(), 1);
    eprintln!(
        "20k projects / 2k Quiver: snapshot {:?}, JSON {} bytes",
        start.elapsed(),
        serde_json::to_vec(&snapshot).unwrap().len()
    );
}

#[test]
fn portable_import_preserves_legacy_and_never_overwrites() {
    use quiver_scout::store::import_portable_data;
    let root = tempfile::tempdir().unwrap();
    let legacy = root.path().join("legacy");
    let target = root.path().join("Quiver-Scout-data");
    let store = Store::open(legacy.clone()).unwrap();
    // Leave a WAL transaction committed but not checkpointed.
    let conn = store.conn().unwrap();
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; INSERT INTO seen VALUES ('old','2026-01-01');").unwrap();
    let shared = root.path().join("shared.json");
    let entries = br#"{"version":1,"decisions":{"a":{"list":"waiting","note":"legacy"}}}"#;
    fs::write(&shared, entries).unwrap();
    fs::write(legacy.join("settings.json"), serde_json::to_vec(&json!({"theme":"dark","decisions_path":shared})).unwrap()).unwrap();
    let settings_before = fs::read(legacy.join("settings.json")).unwrap();
    let db_before = fs::read(legacy.join("scout.db")).unwrap();
    import_portable_data(&target, &legacy).unwrap();
    let copied = Store::open(target.clone()).unwrap();
    assert_eq!(copied.seen().unwrap()["old"], "2026-01-01");
    assert_eq!(copied.entries("decisions").unwrap()["a"]["note"], "legacy");
    assert_eq!(copied.settings().unwrap()["theme"], "dark");
    assert_eq!(copied.settings().unwrap()["decisions_path"], "");
    copied.save_entries("decisions", &Default::default()).unwrap();
    import_portable_data(&target, &legacy).unwrap();
    assert!(copied.entries("decisions").unwrap().is_empty());
    assert_eq!(fs::read(&shared).unwrap(), entries.as_slice());
    assert_eq!(fs::read(legacy.join("settings.json")).unwrap(), settings_before);
    assert_eq!(fs::read(legacy.join("scout.db")).unwrap(), db_before);
}

#[test]
fn portable_import_failure_is_not_partial() {
    use quiver_scout::store::import_portable_data;
    let root = tempfile::tempdir().unwrap();
    let legacy = root.path().join("legacy");
    let target = root.path().join("Quiver-Scout-data");
    fs::create_dir(&legacy).unwrap();
    fs::write(legacy.join("settings.json"), "invalid JSON").unwrap();
    assert!(import_portable_data(&target, &legacy).is_err());
    assert!(!target.exists());
    assert_eq!(fs::read_to_string(legacy.join("settings.json")).unwrap(), "invalid JSON");
}
