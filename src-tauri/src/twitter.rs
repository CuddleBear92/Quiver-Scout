use crate::{model::*, net::*};
use anyhow::{bail, Result};
use regex::Regex;
use serde_json::{json, Value};
use std::{collections::BTreeSet, time::Duration};
fn regex(p: &str) -> Regex {
    Regex::new(p).unwrap()
}
pub fn handle(raw: &str) -> Option<String> {
    let name=regex(r"(?:x\.com|twitter\.com|fxtwitter\.com|fixupx\.com|nitter\.[a-z.]+)/(@?[A-Za-z0-9_]{1,15})").captures(raw).map(|x|x[1].to_owned()).unwrap_or_else(||raw.trim().into());
    let name = name.trim_start_matches('@').trim_matches('/').trim();
    regex(r"^[A-Za-z0-9_]{1,15}$")
        .is_match(name)
        .then(|| name.into())
}
fn title(x: &str) -> String {
    if x.chars().any(char::is_lowercase) {
        return x.into();
    }
    let mut out = Vec::<String>::new();
    for (n, w) in x.split(' ').enumerate() {
        let core: String = w.chars().filter(char::is_ascii_alphanumeric).collect();
        let v = if [
            "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "PC",
            "HD", "3D", "2D", "VR",
        ]
        .contains(&core.as_str())
            || core.chars().any(|c| c.is_ascii_digit())
        {
            w.into()
        } else if n > 0
            && [
                "of", "the", "a", "an", "and", "in", "on", "for", "to", "with", "at", "by", "or",
                "vs",
            ]
            .contains(&core.to_ascii_lowercase().as_str())
            && !out.last().is_some_and(|x| x.ends_with(':'))
        {
            w.to_lowercase()
        } else {
            let mut c = w.chars();
            c.next()
                .map(|x| x.to_uppercase().to_string() + &c.as_str().to_lowercase())
                .unwrap_or_default()
        };
        out.push(v)
    }
    out.join(" ")
}
pub fn parse_post(v: &Value, own: &str) -> Value {
    let raw = s(&v["text"]);
    let first = raw
        .lines()
        .map(str::trim)
        .find(|x| !x.is_empty())
        .unwrap_or("");
    let facets = arr(&v["raw_text"]["facets"]);
    let urls = if facets.is_empty() {
        regex(r"https?://[^\s)\]]+")
            .find_iter(raw)
            .map(|m| m.as_str().into())
            .collect()
    } else {
        facets
            .iter()
            .filter(|v| v["type"] == "url")
            .map(|v| strv(&v["replacement"]))
            .collect::<Vec<_>>()
    };
    let skip = regex(
        r"(^|\.)(x\.com|twitter\.com|t\.co|fxtwitter\.com|fixupx\.com|twimg\.com|youtube\.com|youtu\.be|discord\.gg|discord\.com|patreon\.com|ko-fi\.com|twitch\.tv|instagram\.com|tiktok\.com|bsky\.app|reddit\.com|facebook\.com|threads\.net|linktr\.ee|buymeacoffee\.com|paypal\.com|kick\.com)$",
    );
    let file = regex(
        r"(?i)^[^/]+\.(zip|rar|7z|exe|iso|rom|bin|z64|n64|nds|gba|wad|pak|xex|elf|nsp|xci|apk|tar|gz)$",
    );
    let mut links = Vec::new();
    for u in urls {
        if let Some((k, url)) = canonical(&u) {
            let host = k.split('/').next().unwrap_or("");
            if !skip.is_match(host) && host != own && !file.is_match(&k) && !links.contains(&url) {
                links.push(url)
            }
        }
    }
    let end =
        regex(r"(?i)\s+(?:gets|is|are|now|has|have|receives|lands|arrives|comes|hits|goes|runs)\b");
    let clean = first
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim();
    let game = end
        .find(clean)
        .filter(|m| m.start() >= 2)
        .map(|m| title(clean[..m.start()].trim_matches([' ', ':', '-', '–', '—'])))
        .unwrap_or_default();
    let tail = end
        .find(first)
        .map(|x| &first[x.end()..])
        .unwrap_or(first)
        .to_ascii_lowercase();
    let systems = [
        ("PC", r"\b(windows|pc)\b"),
        ("Linux", r"\blinux\b"),
        ("Mac", r"\b(mac|macos|osx)\b"),
        ("Android", r"\bandroid\b"),
        ("iOS", r"\b(ios|iphone)\b"),
        ("Switch", r"\bswitch\b"),
        ("PS Vita", r"\bvita\b"),
        ("Web", r"\b(browser|web)\b"),
        ("Meta Quest", r"\bquest\b"),
    ]
    .into_iter()
    .filter(|(_, p)| regex(p).is_match(&tail))
    .map(|(x, _)| x)
    .collect::<Vec<_>>()
    .join(", ");
    let low = raw.to_lowercase();
    let method = if low.contains("decompil") {
        "Decomp"
    } else if low.contains("recomp") {
        "Recomp"
    } else if low.contains("browser") {
        "Web port"
    } else if low.contains("port") {
        "Port"
    } else {
        ""
    };
    let time = v["created_timestamp"]
        .as_i64()
        .and_then(|x| chrono::DateTime::<chrono::Utc>::from_timestamp(x, 0));
    let date = time
        .map(|x| x.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let time = time
        .map(|x| x.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();
    json!({"id":strv(&v["id"]),"url":v["url"],"account":v["author"]["screen_name"],"date":date,"time":time,"text":first.chars().take(300).collect::<String>(),"game":game,"method":method,"runs_on":systems,"links":links,"likes":v["likes"].as_i64().unwrap_or(0),"views":v["views"].as_i64().unwrap_or(0)})
}
fn get(ctx: &Context, url: &str, name: &str) -> Result<Value> {
    let mut error = String::new();
    for (n, wait) in [
        0, 2, 2, 3, 3, 3, 5, 5, 5, 5, 8, 8, 8, 10, 10, 15, 15, 20, 30, 45, 60,
    ]
    .into_iter()
    .enumerate()
    {
        if wait > 0 {
            if n == 1 || n % 5 == 0 {
                ctx.say(&format!("Twitter/X @{name}: retry {n}"), 0, 0)
            }
            std::thread::sleep(Duration::from_secs(wait))
        }
        match ctx.request(url, Default::default(), 1).and_then(|r| {
            if r.status().is_success() {
                Context::json_response(r)
            } else {
                bail!("HTTP {}", r.status())
            }
        }) {
            Ok(v) => return Ok(v),
            Err(e) => error = e.to_string(),
        }
    }
    bail!("FxTwitter did not answer: {error}")
}
fn read_pages(
    ctx: &Context,
    name: &str,
    known: &BTreeSet<String>,
    own: &str,
    mut cursor: String,
    history: bool,
    cache: &mut Entries,
    st: &mut Value,
) -> Result<(String, bool)> {
    for n in 0..50 {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(10))
        }
        let url = format!(
            "https://api.fxtwitter.com/2/profile/{name}/statuses{}",
            if cursor.is_empty() {
                String::new()
            } else {
                format!("?cursor={}", encode(&cursor))
            }
        );
        let data = get(ctx, &url, name)?;
        let posts: Vec<_> = arr(&data["results"])
            .iter()
            .filter(|p| p["type"] == "status")
            .map(|p| parse_post(p, own))
            .collect();
        if posts.is_empty() {
            return Ok((cursor, true));
        }
        let nxt = strv(&data["cursor"]["bottom"]);
        let mut hit = false;
        for mut p in posts {
            hit |= known.contains(s(&p["id"]));
            if !s(&p["url"]).is_empty() {
                p["author"] = p["account"].clone();
                p["account"] = json!(name);
                let url = s(&p["url"]).to_owned();
                cache.insert(url, json!({"version":p["id"],"data":p}));
            }
        }
        if history {
            st["history_cursor"] = json!(nxt);
            ctx.store.save_pages("twitter", cache)?;
        }
        ctx.say(&format!("Twitter/X @{name}: page {}", n + 1), n + 1, 0);
        if !history && hit {
            return Ok((nxt, false));
        }
        if nxt.is_empty() || nxt == cursor {
            return Ok((String::new(), true));
        }
        cursor = nxt;
    }
    Ok((cursor, false))
}
pub fn items(cache: &Entries) -> Vec<Item> {
    let mut out = Vec::new();
    for (u, v) in cache {
        let p = &v["data"];
        for url in strings(&p["links"]) {
            let mut i = Item::new("twitter", &url);
            i.title = i.key.rsplit('/').next().unwrap_or(&url).to_owned();
            i.author = i.key.split('/').nth(1).unwrap_or("").into();
            i.game = strv(&p["game"]);
            i.page = first(s(&p["url"]), u).into();
            i.method = strv(&p["method"]);
            i.added = strv(&p["date"]);
            i.slug = strv(&p["id"]);
            i.extra = obj(
                &json!({"post":p["text"],"account":p["account"],"likes":p["likes"],"views":p["views"],"runs_on":p["runs_on"]}),
            );
            out.push(i)
        }
    }
    out
}
pub fn fetch(ctx: &Context, settings: &Value) -> Result<Vec<Item>> {
    let accounts = strings(&settings["twitter_accounts"])
        .into_iter()
        .filter_map(|a| handle(&a))
        .collect::<Vec<_>>();
    let followed: BTreeSet<_> = accounts.iter().map(|a| a.to_ascii_lowercase()).collect();
    let mut cache = ctx.store.pages("twitter")?;
    let mut status = obj(&ctx.store.meta("twitter_status")?);
    cache.retain(|_, e| followed.contains(&s(&e["data"]["account"]).to_ascii_lowercase()));
    status.retain(|a, _| followed.contains(&a.to_ascii_lowercase()));
    for (n, name) in accounts.iter().enumerate() {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(10))
        }
        let mut st = status.get(name).cloned().unwrap_or(json!({}));
        let known = cache
            .values()
            .filter(|e| s(&e["data"]["account"]).eq_ignore_ascii_case(name))
            .map(|e| strv(&e["data"]["id"]))
            .collect::<BTreeSet<_>>();
        let before = cache.len();
        let result = (|| -> Result<()> {
            let info = get(ctx, &format!("https://api.fxtwitter.com/{name}"), name)?;
            let user = &info["user"];
            let site = strv(&user["website"]["url"]);
            let own = canonical(&site)
                .map(|(k, _)| k.split('/').next().unwrap_or("").to_owned())
                .unwrap_or_default();
            st["name"] = user["name"].clone();
            st["website"] = json!(site);
            st["posts_on_x"] = user["tweets"].clone();
            st["own_site"] = json!(own);
            std::thread::sleep(Duration::from_secs(10));
            let restart = st["restart"] == true;
            st["restart"] = json!(false);
            if known.is_empty() || ctx.full || restart {
                let (c, done) = read_pages(
                    ctx,
                    name,
                    &BTreeSet::new(),
                    &own,
                    String::new(),
                    true,
                    &mut cache,
                    &mut st,
                )?;
                st["history_cursor"] = json!(c);
                st["complete"] = json!(done)
            } else {
                read_pages(
                    ctx,
                    name,
                    &known,
                    &own,
                    String::new(),
                    false,
                    &mut cache,
                    &mut st,
                )?;
                let cursor = strv(&st["history_cursor"]);
                if st["complete"] != true && !cursor.is_empty() {
                    std::thread::sleep(Duration::from_secs(10));
                    let (c, done) = read_pages(
                        ctx,
                        name,
                        &BTreeSet::new(),
                        &own,
                        cursor,
                        true,
                        &mut cache,
                        &mut st,
                    )?;
                    st["history_cursor"] = json!(c);
                    st["complete"] = json!(done)
                }
            }
            st.as_object_mut().unwrap().remove("error");
            st["read"] = json!(now());
            Ok(())
        })();
        if let Err(e) = result {
            st["error"] = json!(e.to_string());
            st["tried"] = json!(now());
            ctx.say(
                &format!("Twitter/X @{name}: retaining posts after error"),
                n + 1,
                accounts.len(),
            )
        }
        let mine = cache
            .values()
            .filter(|e| s(&e["data"]["account"]).eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        st["new"] = json!(cache.len().saturating_sub(before));
        st["posts"] = json!(mine.len());
        st["last_post"] = json!(mine
            .iter()
            .map(|e| first(s(&e["data"]["time"]), s(&e["data"]["date"])))
            .max()
            .unwrap_or(""));
        status.insert(name.clone(), st);
        ctx.store.save_pages("twitter", &cache)?;
        ctx.store.set_meta("twitter_status", &json!(status))?;
    }
    ctx.store.save_pages("twitter", &cache)?;
    ctx.store.set_meta("twitter_status", &json!(status))?;
    Ok(items(&cache))
}
