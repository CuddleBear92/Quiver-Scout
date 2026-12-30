use crate::{model::*, net::*};
use anyhow::{bail, Result};
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicUsize, Ordering},
};

const QUIVER: &str = "https://api.quiverlauncher.com/api/v1";
// Existing, read-only Quiver Launcher API fallback from the original maintained
// Quiver Scout implementation, quiver_scout/sources/quiver.py at fc4ebe0da0f53456690805f0451ec4494d514617.
// The original uses this exact Convex deployment for uncached Down in Quiver
// checks because api.quiverlauncher.com is Cloudflare-cached for up to 20 minutes.
// Preserving that user-requested feature; no credentials or writes are sent.
pub const LIVE: &str = "https://famous-wildebeest-660.convex.site/api/v1";
fn extra(i: &mut Item, v: &Value, keys: &[&str]) {
    for k in keys {
        let x = &v[*k];
        if !x.is_null() && x != false && x != "" && x.as_i64() != Some(0) {
            i.extra.insert(k.to_string(), x.clone());
        }
    }
}
fn re(p: &str) -> Regex {
    static CACHE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Regex>>> =
        std::sync::LazyLock::new(Default::default);
    CACHE
        .lock()
        .expect("regex cache")
        .entry(p.into())
        .or_insert_with(|| Regex::new(p).expect("constant regex"))
        .clone()
}
fn capture(p: &str, v: &str) -> String {
    re(p)
        .captures(v)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
        .unwrap_or_default()
}
fn html(v: &str) -> String {
    html_escape::decode_html_entities(v).into_owned()
}
fn plain(v: &str) -> String {
    html(&re(r"<[^>]+>").replace_all(v, "")).trim().to_owned()
}
fn text(i: &Value, k: &str) -> String {
    strv(&i[k])
}

pub fn recomp(v: &Value, scores: &Value) -> Vec<Item> {
    arr(&v["apps"])
        .iter()
        .filter_map(|a| {
            if s(&a["repo"]).is_empty() {
                return None;
            }
            let mut i = Item::new(
                "recomplauncher",
                &provider(first(s(&a["host"]), "github"), s(&a["repo"]), ""),
            );
            i.title = text(a, "name");
            i.game = text(a, "game");
            i.slug = text(a, "id");
            if !i.slug.is_empty() {
                i.page = format!("https://recomplauncher.com/game/{}", i.slug)
            }
            i.platform = text(a, "origin");
            i.author = text(a, "author");
            i.added = day(&a["added"]);
            i.released = day(&a["released"]);
            i.version = first(s(&a["tag"]), s(&a["version"])).into();
            extra(
                &mut i,
                a,
                &[
                    "status",
                    "archived",
                    "soon",
                    "stars",
                    "downloads",
                    "players",
                    "releases",
                    "first",
                ],
            );
            let score = &scores[&i.slug];
            if score["n"].as_i64().unwrap_or(0) > 0 {
                i.extra.insert("score".into(), score["score"].clone());
                i.extra.insert("reports".into(), score["n"].clone());
            }
            if !arr(&a["systems"]).is_empty() {
                i.extra
                    .insert("runs_on".into(), json!(strings(&a["systems"]).join(", ")));
            }
            Some(i)
        })
        .collect()
}
pub fn buddy(v: &Value) -> Vec<Item> {
    arr(&v["games"])
        .iter()
        .filter_map(|g| {
            if s(&g["repoUrl"]).is_empty() {
                return None;
            }
            let mut i = Item::new("decompbuddy", s(&g["repoUrl"]));
            i.title = first(s(&g["project"]), s(&g["title"])).into();
            i.game = text(g, "title");
            i.slug = text(g, "slug");
            if !i.slug.is_empty() {
                i.page = format!("https://decompbuddy.com/games/{}", i.slug)
            }
            i.platform = text(g, "console");
            i.author = s(&g["repo"]).split('/').next().unwrap_or("").into();
            i.added = day(&g["listedAt"]);
            i.version = text(g, "version");
            if !i.version.is_empty() {
                i.released = day(&g["updatedAt"])
            }
            i.pushed = day(&g["facts"]["pushedAt"]);
            extra(&mut i, g, &["stars", "downloads"]);
            let f = &g["facts"];
            extra(&mut i, f, &["archived"]);
            for (k, v) in [
                ("builds", json!(strings(&g["platforms"]).join(", "))),
                ("prerelease", json!(g["status"] == "prerelease")),
                ("ai", f["aiUse"].clone()),
                ("completeness", f["completeness"].clone()),
                ("taken_down", f["takedown"].clone()),
                ("via", json!(strings(&g["sources"]).join(", "))),
            ] {
                if !v.is_null()
                    && v != false
                    && v != ""
                    && v.as_i64() != Some(0)
                    && v != "unknown"
                    && v != "none"
                {
                    i.extra.insert(k.into(), v);
                }
            }
            Some(i)
        })
        .collect()
}
fn unbaked_item(g: &Value, p: &Value, added: &Value) -> Option<Item> {
    let methods = strings(&p["methods"]);
    if s(&p["url"]).is_empty()
        || p["general_tool"] == true
        || (!methods.is_empty() && methods.iter().all(|m| m == "Agent environment"))
    {
        return None;
    }
    let mut i = Item::new("unbaked", s(&p["url"]));
    i.title = text(p, "name");
    i.game = text(g, "title");
    i.slug = first(s(&g["slug"]), s(&g["game"])).into();
    i.page = if s(&g["url"]).is_empty() {
        format!("https://unbaked.games/games/{}/", i.slug)
    } else {
        text(g, "url")
    };
    i.method = methods
        .into_iter()
        .filter(|m| m != "Agent environment")
        .collect::<Vec<_>>()
        .join(", ");
    i.platform = text(g, "platform");
    i.added = if p["added"].is_null() {
        day(added)
    } else {
        day(&p["added"])
    };
    i.pushed = day(&p["last_push"]);
    extra(&mut i, p, &["stars", "archived", "license"]);
    if !arr(&p["runs_on"]).is_empty() {
        i.extra
            .insert("runs_on".into(), json!(strings(&p["runs_on"]).join(", ")));
    }
    Some(i)
}
pub fn unbaked_additions(v: &Value) -> Vec<Item> {
    arr(&v["weeks"])
        .iter()
        .flat_map(|w| arr(&w["games"]))
        .flat_map(|g| {
            arr(&g["projects"])
                .iter()
                .filter_map(move |p| unbaked_item(g, p, &g["added"]))
        })
        .collect()
}

pub fn sitemap(page: &str, site: &str) -> BTreeMap<String, String> {
    re(r"(?s)<url>\s*<loc>([^<]+)</loc>\s*(?:<lastmod>([^<]+)</lastmod>)?")
        .captures_iter(page)
        .filter_map(|c| {
            let u = c[1].trim();
            let parsed = url::Url::parse(u).ok()?;
            if parsed.scheme() != "https" {
                return None;
            }
            let path = parsed.path().trim_matches('/');
            let good = if site == "playported" {
                parsed.host_str() == Some("playported.com") && path.starts_with("ports/")
            } else {
                parsed.host_str() == Some("clonedgames.com")
                    && !path.contains('/')
                    && ![
                        "originals",
                        "compare",
                        "themes",
                        "decompilations",
                        "engines",
                        "genres",
                        "blog",
                        "contact",
                        "privacy",
                        "dmca",
                        "about",
                        "terms",
                        "",
                    ]
                    .contains(&path)
            };
            good.then(|| {
                (
                    u.to_string(),
                    c.get(2)
                        .map(|m| m.as_str().trim().to_owned())
                        .unwrap_or_default(),
                )
            })
        })
        .collect()
}
fn ld_nodes(page: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for c in re(r"(?s)<script[^>]*application/ld\+json[^>]*>(.*?)</script>").captures_iter(page) {
        if let Ok(v) = serde_json::from_str::<Value>(&c[1]) {
            if let Some(graph) = v["@graph"].as_array() {
                out.extend(graph.clone())
            } else {
                out.push(v)
            }
        }
    }
    out
}
pub fn parse_port(url: &str, page: &str) -> Value {
    let link = html(&capture(r#"<a class="btn primary" href="([^"]+)""#, page));
    if link.is_empty() {
        return Value::Null;
    }
    let (mut game, mut platform, mut modified) = (String::new(), String::new(), String::new());
    for n in ld_nodes(page) {
        match s(&n["@type"]) {
            "VideoGame" => {
                game = html(s(&n["name"]));
                platform = text(&n, "gamePlatform")
            }
            "WebPage" => modified = day(&n["dateModified"]),
            _ => {}
        }
    }
    let m = plain(&capture(r#"(?s)class="project-meta"[^>]*>(.*?)</p>"#, page));
    let parts: Vec<_> = m.split('·').map(str::trim).collect();
    json!({"url":link,"title":plain(&capture(r#"(?s)class="project-name"[^>]*>(.*?)</p>"#,page)),"game":game,"platform":platform,"method":parts.first().unwrap_or(&""),"author":parts.iter().find_map(|p|p.strip_prefix("by ")).unwrap_or(""),"added":modified,"slug":capture(r"/ports/(\d+)-",url)})
}
pub fn parse_clone(url: &str, page: &str) -> Value {
    let Some(g) = ld_nodes(page)
        .into_iter()
        .rev()
        .find(|n| n["@type"] == "VideoGame")
    else {
        return Value::Null;
    };
    let link = if let Some(a) = g["sameAs"].as_array() {
        a.first().map(strv).unwrap_or_default()
    } else {
        text(&g, "sameAs")
    };
    if link.is_empty() {
        return Value::Null;
    }
    let body = page.split("self.__next_f").next().unwrap_or(page);
    let original: BTreeMap<String, String> = re(r#"(?s)href="/originals/([^"]+)"[^>]*>(.*?)</a>"#)
        .captures_iter(body)
        .map(|c| (c[1].into(), plain(&c[2])))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let based = if g["isBasedOn"].is_string() {
        vec![text(&g, "isBasedOn")]
    } else {
        strings(&g["isBasedOn"])
    };
    let games = based
        .iter()
        .map(|x| {
            let slug = x.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            original.get(slug).cloned().unwrap_or_else(|| {
                slug.split('-')
                    .map(|w| {
                        let mut c = w.chars();
                        c.next()
                            .map(|x| x.to_uppercase().to_string() + c.as_str())
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        })
        .collect::<Vec<_>>();
    let method = match capture(r">\s*(Decompilation|Recompilation|Disassembly)\s*<", body).as_str()
    {
        "Decompilation" => "Decomp",
        "Recompilation" => "Recomp",
        "Disassembly" => "Disassembly",
        _ => "Clone",
    };
    json!({"url":link,"title":html(s(&g["name"])),"game":games.join("; "),"method":method,"clone":method=="Clone","slug":url.trim_end_matches('/').rsplit('/').next().unwrap_or("")})
}
fn page_item(site: &str, u: &str, p: &Value, version: &str) -> Item {
    let mut i = Item::new(site, s(&p["url"]));
    i.title = text(p, "title");
    i.game = text(p, "game");
    i.page = u.into();
    i.method = text(p, "method");
    i.platform = text(p, "platform");
    i.author = text(p, "author");
    i.added = text(p, "added");
    i.slug = text(p, "slug");
    if site == "clonedgames" {
        if p["clone"] == true {
            i.extra.insert("clone".into(), json!(true));
        } else {
            i.extra.insert(
                "updated".into(),
                json!(version.chars().take(10).collect::<String>()),
            );
        }
    }
    i
}

pub fn osgame(page: &str) -> Vec<Item> {
    let game_re = re(
        r#"(?s)<dt id=("[^"]+"|[^ >]+) class=searchable>\s*<a href="?([^ ">]+)"?>([^<]+)</a>(.*?)</dt>"#,
    );
    let platforms = re(r#"class="tag platforms ([\w-]+)" data-name=[\w-]+>\s*([^<]*?)\s*<"#);
    let mut games = BTreeMap::new();
    for c in game_re.captures_iter(page) {
        games
            .entry(html(c[1].trim_matches('"')))
            .or_insert_with(|| {
                (
                    html(c[3].trim()),
                    c[2].to_owned(),
                    platforms
                        .captures_iter(&c[4])
                        .map(|p| {
                            if p[2].trim().is_empty() {
                                p[1].replace('-', " ")
                            } else {
                                p[2].trim().to_owned()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            });
    }
    let attr = |page: &str, k: &str| {
        html(capture(&format!(r#"data-{k}=("[^"]*"|[^ >]+)"#), page).trim_matches('"'))
            .trim()
            .to_owned()
    };
    let mut out = Vec::new();
    for part in page
        .split("itemtype=http://schema.org/SoftwareSourceCode>")
        .skip(1)
    {
        let part = part.split("</dd>").next().unwrap_or("");
        let tags = attr(part, "tags");
        let kind = ["remake", "official", "clone", "similar", "tool"]
            .into_iter()
            .find(|k| tags.split_whitespace().any(|t| t == *k))
            .unwrap_or("");
        if kind == "tool" {
            continue;
        }
        let repo = capture(r#"itemprop=codeRepository href="?([^ ">]+)"#, part);
        let home = capture(r#"href="?([^ ">]+)"? itemprop=url"#, part);
        let link = html(first(&repo, &home));
        if link.is_empty() {
            continue;
        }
        let mut i = Item::new("osgameclones", &link);
        i.slug = attr(part, "name");
        i.title = html(first(
            &capture(r"<span itemprop=name>([^<]+)</span>", part),
            &i.slug,
        ));
        if let Some((t, h, p)) = games.get(&attr(part, "parent")) {
            i.game = t.clone();
            i.platform = p.clone();
            i.page = if h.starts_with('/') {
                format!("https://osgameclones.com{h}")
            } else {
                h.clone()
            }
        }
        i.method = match kind {
            "remake" => "Remake",
            "official" => "Source release",
            "clone" => "Clone",
            "similar" => "Similar",
            _ => "",
        }
        .into();
        if ["clone", "similar"].contains(&kind) {
            i.extra.insert("clone".into(), json!(true));
        } else {
            i.extra.insert(
                "updated".into(),
                json!(attr(part, "updated").chars().take(10).collect::<String>()),
            );
        }
        out.push(i)
    }
    out
}
pub fn trilarion(letter: &str, page: &str) -> Vec<Item> {
    let entries: Vec<_> = re(r#"<div id="([^"]+)" class="box">"#)
        .captures_iter(page)
        .filter_map(|c| Some((c[1].to_owned(), c.get(0)?.start(), c.get(0)?.end())))
        .collect();
    let links = |block: &str, label: &str| {
        let line = capture(&format!(r"(?s){label}: (.*?)<br>"), block);
        re(r#"(?s)href="([^"]+)"[^>]*>(.*?)</a>"#)
            .captures_iter(&line)
            .map(|c| (html(&c[1]), plain(&c[2])))
            .collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    for (n, (id, _, start)) in entries.iter().enumerate() {
        let end = entries.get(n + 1).map(|x| x.1).unwrap_or_else(|| {
            page[*start..]
                .find("<footer")
                .map(|i| *start + i)
                .unwrap_or(page.len())
        });
        let block = &page[*start..end];
        let tags: Vec<_> = re(r#"class="tag[^"]*"[^>]*>([^<]+)<"#)
            .captures_iter(block)
            .map(|c| html(c[1].trim()))
            .collect();
        let remake = tags.iter().any(|x| x == "remake");
        if !remake && !tags.iter().any(|x| x == "clone") {
            continue;
        }
        let urls = links(block, r"Code repositor(?:y|ies)")
            .into_iter()
            .chain(links(block, r"Homepages?"));
        let Some((url, _)) = urls.filter(|(u, _)| u.starts_with("http")).next() else {
            continue;
        };
        let mut i = Item::new("trilarion", &url);
        i.title = plain(&capture(
            r#"(?s)class="level-item title is-4">(.*?)</div>"#,
            block,
        ));
        if i.title.is_empty() {
            i.title = id.clone()
        }
        i.game = links(block, r"Inspirations?")
            .into_iter()
            .map(|(_, t)| t)
            .collect::<Vec<_>>()
            .join("; ");
        i.page = format!("https://trilarion.github.io/opensourcegames/games/{letter}.html#{id}");
        i.method = if remake { "Remake" } else { "Clone" }.into();
        i.slug = id.clone();
        if !remake {
            i.extra.insert("clone".into(), json!(true));
        }
        let state = re(r#"<span class="has-text-weight-bold">([^<]+)</span>"#)
            .captures_iter(block)
            .map(|c| c[1].to_string())
            .collect::<Vec<_>>()
            .join(", ");
        if !state.is_empty() {
            i.extra.insert("state".into(), json!(state));
        }
        let mut seen = BTreeSet::new();
        let runs = re(r#"href="platforms\.html#[^"]+" title="([^"]+)""#)
            .captures_iter(block)
            .map(|c| c[1].to_string())
            .filter(|p| !p.contains("Unknown") && seen.insert(p.clone()))
            .collect::<Vec<_>>()
            .join(", ");
        if !runs.is_empty() {
            i.extra.insert("runs_on".into(), json!(runs));
        }
        out.push(i)
    }
    out
}

fn quiver_pages(
    ctx: &Context,
    base: &str,
    path: &str,
    until: Option<&BTreeSet<String>>,
) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    let mut cursor = String::new();
    let mut seen = BTreeSet::new();
    loop {
        let url = format!(
            "{base}{path}{}limit=100{}",
            if path.contains('?') { "&" } else { "?" },
            if cursor.is_empty() {
                String::new()
            } else {
                format!("&cursor={}", encode(&cursor))
            }
        );
        let v = ctx.json(&url, false)?;
        if !v["items"].is_array() {
            bail!("Unexpected Quiver response")
        }
        all.extend(arr(&v["items"]).iter().cloned());
        ctx.say(&format!("Quiver: {} items", all.len()), all.len(), 0);
        cursor = text(&v, "nextCursor");
        if v["isDone"] == true
            || cursor.is_empty()
            || until.is_some_and(|want| want.iter().all(|x| all.iter().any(|a| s(&a["slug"]) == x)))
        {
            return Ok(all);
        }
        if !seen.insert(cursor.clone()) {
            bail!("Repeated Quiver cursor")
        }
    }
}
pub fn quiver_csv(path: &str) -> Result<Vec<Item>> {
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
    let heads = reader
        .headers()?
        .iter()
        .map(|h| {
            h.to_ascii_lowercase()
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    let find = |names: &[&str]| {
        names
            .iter()
            .find_map(|x| heads.iter().position(|h| h == x))
            .or_else(|| {
                names
                    .iter()
                    .find_map(|x| heads.iter().position(|h| h.contains(x)))
            })
    };
    let url = find(&[
        "url",
        "repository",
        "repo",
        "source",
        "sourceurl",
        "repourl",
        "github",
        "link",
    ])
    .ok_or_else(|| anyhow::anyhow!("CSV has no URL column"))?;
    let title = find(&["title", "projectname", "project", "name", "app"]);
    let game = find(&["game", "games", "gametitle"]);
    let slug = find(&["slug", "id"]);
    let mut out = Vec::new();
    for row in reader.records() {
        let row = row?;
        let get = |n: Option<usize>| n.and_then(|i| row.get(i)).unwrap_or("").trim().to_owned();
        let mut i = Item::new("quiver", &get(Some(url)));
        i.title = get(title);
        i.game = get(game);
        i.slug = get(slug);
        if !i.slug.is_empty() {
            i.page = format!("https://quiverlauncher.com/apps/{}", i.slug)
        }
        if !i.key.is_empty() {
            out.push(i)
        }
    }
    Ok(out)
}
fn quiver(ctx: &Context, settings: &Value) -> Result<Vec<Item>> {
    if !s(&settings["quiver_csv"]).is_empty() {
        return quiver_csv(s(&settings["quiver_csv"]));
    }
    let (status, base) = match quiver_pages(ctx, QUIVER, "/release-status", None) {
        Ok(v) => (v, QUIVER),
        Err(_) => (quiver_pages(ctx, LIVE, "/release-status", None)?, LIVE),
    };
    let mut cache = if ctx.full {
        Entries::new()
    } else {
        ctx.store.pages("quiver")?
    };
    let slugs: BTreeSet<_> = status.iter().map(|a| text(a, "slug")).collect();
    let unknown: BTreeSet<_> = slugs
        .iter()
        .filter(|s| !cache.contains_key(*s))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        let apps = if unknown.len() > 300 {
            quiver_pages(ctx, base, "/apps?sort=name", None)?
        } else {
            quiver_pages(ctx, base, "/apps?sort=added", Some(&unknown))?
        };
        for a in apps {
            let games = arr(&a["games"])
                .iter()
                .map(|x| text(x, "title"))
                .collect::<Vec<_>>();
            cache.insert(text(&a,"slug"),json!({"version":"","data":{"name":a["name"],"projectName":a["projectName"],"games":games,"consoles":a["consoles"],"projectType":a["projectType"],"developer":a["developer"]["name"],"addedAt":a["addedAt"]}}));
        }
    }
    cache.retain(|k, _| slugs.contains(k));
    ctx.store.save_pages("quiver", &cache)?;
    Ok(status
        .iter()
        .map(|a| {
            let slug = text(a, "slug");
            let summary = cache.get(&slug).map(|v| &v["data"]).unwrap_or(&Value::Null);
            let mut i = Item::new(
                "quiver",
                &provider(s(&a["provider"]), s(&a["repository"]), s(&a["host"])),
            );
            i.title = first(
                s(&summary["projectName"]),
                first(s(&summary["name"]), &slug),
            )
            .into();
            i.slug = slug;
            i.game = strings(&summary["games"]).join("; ");
            i.page = format!("https://quiverlauncher.com/apps/{}", i.slug);
            i.method = text(summary, "projectType");
            i.platform = strings(&summary["consoles"]).join(", ");
            i.author = text(summary, "developer");
            i.added = day(&summary["addedAt"]);
            let latest = if a["latestUpstream"].is_object() {
                &a["latestUpstream"]
            } else {
                &a["verified"]
            };
            i.released = day(&latest["releasedAt"]);
            i.version = text(latest, "version");
            i.extra = obj(&json!({"provider":a["provider"],"name":summary["name"]}));
            i
        })
        .collect())
}
fn paged(ctx: &Context, site: &str) -> Result<Vec<Item>> {
    let url = format!("https://{}.com/sitemap.xml", site);
    let pages = sitemap(&ctx.text(&url, true)?, site);
    if pages.is_empty() {
        bail!("No project pages in sitemap")
    }
    let mut cache = ctx.store.pages(site)?;
    let stale: Vec<_> = pages
        .iter()
        .filter(|(u, v)| ctx.full || cache.get(*u).is_none_or(|a| s(&a["version"]) != v.as_str()))
        .collect();
    let count = AtomicUsize::new(0);
    ctx.say(
        &format!("{site}: {} changed pages", stale.len()),
        0,
        stale.len(),
    );
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let results = pool.install(|| {
        stale
            .par_iter()
            .map(|(u, v)| {
                let f = ctx.text(u, false).map(|p| {
                    if site == "playported" {
                        parse_port(u, &p)
                    } else {
                        parse_clone(u, &p)
                    }
                });
                let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 25 == 0 || n == stale.len() {
                    ctx.say(site, n, stale.len())
                }
                ((*u).clone(), (*v).clone(), f)
            })
            .collect::<Vec<_>>()
    });
    let mut failed = 0;
    for (u, v, r) in results {
        match r {
            Ok(data) => {
                cache.insert(u, json!({"version":v,"data":data}));
            }
            Err(_) => failed += 1,
        }
    }
    cache.retain(|k, _| pages.contains_key(k));
    ctx.store.save_pages(site, &cache)?;
    ctx.say(
        &format!("{site}: {failed} page failures (old data retained)"),
        1,
        1,
    );
    Ok(cache
        .iter()
        .filter(|(_, x)| x["data"].is_object())
        .map(|(u, x)| page_item(site, u, &x["data"], s(&x["version"])))
        .collect())
}
fn unbaked(ctx: &Context, settings: &Value) -> Result<Vec<Item>> {
    let mut items = unbaked_additions(&ctx.json("https://unbaked.games/api/additions.json", true)?);
    if settings["unbaked_full_scan"] != true {
        return Ok(items);
    }
    let games = ctx.json("https://unbaked.games/api/games.json", true)?;
    let mut cache = ctx.store.pages("unbaked")?;
    let stale: Vec<_> = arr(&games["games"])
        .iter()
        .filter(|g| {
            g["has_public_code"] == true
                && (ctx.full
                    || cache
                        .get(s(&g["slug"]))
                        .is_none_or(|x| s(&x["version"]) != s(&g["last_push"])))
        })
        .collect();
    let count = AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let r = pool.install(|| {
        stale
            .par_iter()
            .map(|g| {
                let slug = text(g, "slug");
                let ver = text(g, "last_push");
                let path = if s(&g["json"]).starts_with("https://unbaked.games/") {
                    text(g, "json")
                } else {
                    format!("https://unbaked.games/api/games/{}.json", encode(&slug))
                };
                let value = ctx.json(&path, false);
                let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 25 == 0 || n == stale.len() {
                    ctx.say("unbaked: game records", n, stale.len())
                }
                (slug, ver, value)
            })
            .collect::<Vec<_>>()
    });
    for (slug, v, data) in r {
        if let Ok(data) = data {
            cache.insert(slug, json!({"version":v,"data":data}));
        }
    }
    ctx.store.save_pages("unbaked", &cache)?;
    let mut seen: BTreeSet<_> = items.iter().map(|i| i.key.clone()).collect();
    for game in arr(&games["games"])
        .iter()
        .filter(|g| g["has_public_code"] == true)
    {
        if let Some(v) = cache.get(s(&game["slug"])) {
            let record = &v["data"];
            for i in arr(&record["projects"])
                .iter()
                .filter_map(|p| unbaked_item(record, p, &Value::Null))
            {
                if seen.insert(i.key.clone()) {
                    items.push(i)
                }
            }
        }
    }
    Ok(items)
}
pub fn fetch(ctx: &Context, name: &str, settings: &Value) -> Result<Vec<Item>> {
    ctx.say(name, 0, 0);
    let v = match name {
        "quiver" => quiver(ctx, settings)?,
        "recomplauncher" => {
            let c = ctx.json("https://recomplauncher.com/pc-catalog.json", true)?;
            let scores = ctx
                .json("https://recomplauncher.com/api/play.php?a=scores", true)
                .unwrap_or_default();
            recomp(&c, &scores["pc"])
        }
        "decompbuddy" => {
            buddy(&ctx.json("https://tanookistudios.com/decomp-buddy/catalog.json", true)?)
        }
        "unbaked" => unbaked(ctx, settings)?,
        "playported" | "clonedgames" => paged(ctx, name)?,
        "osgameclones" => osgame(&ctx.text("https://osgameclones.com/", true)?),
        "trilarion" => {
            let mut items = Vec::new();
            let letters = "0ABCDEFGHIJKLMNOPQRSTUVWXYZ";
            for (n, l) in letters.chars().enumerate() {
                items.extend(trilarion(
                    &l.to_string(),
                    &ctx.text(
                        &format!("https://trilarion.github.io/opensourcegames/games/{l}.html"),
                        true,
                    )?,
                ));
                ctx.say("OSGL letter pages", n + 1, 27)
            }
            items
        }
        "twitter" => crate::twitter::fetch(ctx, settings)?,
        _ => bail!("Unknown source {name}"),
    };
    ctx.say(&format!("{name}: {} projects", v.len()), 1, 1);
    Ok(v)
}
