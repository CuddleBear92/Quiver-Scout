use crate::{model::*, net::*};
use anyhow::{bail, Result};
use rayon::prelude::*;
use reqwest::blocking::{Client, Response};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
pub fn down(v: &Value) -> bool {
    ["gone", "blocked", "disabled", "unreachable"].contains(&s(&v["status"]))
}
pub fn due(v: &Value) -> bool {
    let day = match s(&v["status"]) {
        "archived" | "moved" => 30,
        "gone" | "blocked" | "disabled" => 60,
        "unreachable" | "suspect" => 1,
        _ => 14,
    };
    let threshold = (chrono::Local::now().date_naive() - chrono::Duration::days(day)).to_string();
    s(&v["checked"]) < threshold.as_str()
}
pub fn merge(old: &Value, mut new: Value, day: &str) -> Value {
    if new["status"] == "suspect"
        && ["suspect", "unreachable"].contains(&s(&old["status"]))
        && s(&old["checked"]) < day
    {
        new["status"] = json!("unreachable")
    }
    new["checked"] = json!(day);
    if down(&new) {
        for k in ["replacements", "replacements_checked"] {
            if let Some(v) = old.get(k) {
                new[k] = v.clone()
            }
        }
    }
    new
}
fn status(st: &str) -> Value {
    json!({"status":st})
}
fn classify(code: u16) -> Option<Value> {
    match code {
        404 | 410 => Some(status("gone")),
        451 => Some(json!({"status":"blocked","detail":"HTTP 451"})),
        200..=399 => Some(status("ok")),
        _ => None,
    }
}
fn parts(key: &str) -> (&str, &str, &str) {
    let v: Vec<_> = key.split('/').collect();
    (
        v.first().copied().unwrap_or(""),
        v.get(1).copied().unwrap_or(""),
        if v.len() > 2 {
            v.last().copied().unwrap_or("")
        } else {
            ""
        },
    )
}
pub fn supported(items: &[Item], forges: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::from([
        ("github.com".into(), "github".into()),
        ("gitlab.com".into(), "gitlab".into()),
    ]);
    for h in GITEA {
        out.insert(h.into(), "gitea".into());
    }
    for i in items.iter().filter(|i| i.source == "quiver") {
        let p = i.extra.get("provider").map(s).unwrap_or("github");
        if ["github", "gitlab", "gitea"].contains(&p) {
            out.insert(parts(&i.key).0.into(), p.into());
        }
    }
    for (h, v) in obj(forges) {
        if !s(&v["kind"]).is_empty() {
            out.insert(h, "gitea".into());
        }
    }
    out
}
fn host_allowed(host: &str) -> bool {
    if host == "localhost"
        || !host.contains('.')
        || host.ends_with(".local")
        || host.ends_with(".localhost")
        || host.contains(':')
    {
        return false;
    }
    // Public catalog links must not turn into requests to local or private machines.
    use std::net::ToSocketAddrs;
    (host, 443)
        .to_socket_addrs()
        .map(|mut addrs| {
            let mut found = false;
            let public = addrs.all(|a| {
                found = true;
                match a.ip() {
                    std::net::IpAddr::V4(x) => {
                        !(x.is_private()
                            || x.is_loopback()
                            || x.is_link_local()
                            || x.is_broadcast()
                            || x.is_unspecified()
                            || x.is_multicast()
                            || x.octets()[0] == 0
                            || x.octets()[0] >= 224)
                    }
                    std::net::IpAddr::V6(x) => {
                        !(x.is_loopback()
                            || x.is_unspecified()
                            || x.is_multicast()
                            || x.is_unique_local()
                            || x.is_unicast_link_local())
                    }
                }
            });
            found && public
        })
        .unwrap_or(false)
}
fn web_client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("QuiverScout-Rust/0.2")
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5
                || attempt.url().scheme() != "https"
                || !attempt.url().host_str().is_some_and(host_allowed)
            {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}
fn token_client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("QuiverScout-Rust/0.2")
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}
fn token_get(c: &Client, url: &str, token: &str, kind: &str) -> Result<Response> {
    let mut r = c.get(url);
    if !token.is_empty() {
        match kind {
            "github" => r = r.bearer_auth(token),
            "gitlab" => r = r.header("PRIVATE-TOKEN", token),
            _ => {}
        }
    }
    Ok(r.send()?)
}
fn github_batch(c: &Client, batch: &[(String, String)], token: &str) -> Result<Entries> {
    let mut fields = Vec::new();
    for (n, (key, _)) in batch.iter().enumerate() {
        let (_, o, r) = parts(key);
        fields.push(format!("r{n}: repository(owner:{},name:{}) {{ nameWithOwner url isArchived isDisabled isLocked }}",json!(o),json!(r)))
    }
    let response = c
        .post("https://api.github.com/graphql")
        .bearer_auth(token)
        .json(&json!({"query":format!("query {{ {} }}",fields.join(" "))}))
        .send()?;
    if !response.status().is_success() {
        bail!("GitHub API HTTP {}", response.status().as_u16())
    }
    let data = Context::json_response(response)?;
    let mut out = Entries::new();
    if arr(&data["errors"])
        .iter()
        .any(|e| e["type"] == "RATE_LIMITED")
    {
        bail!("GitHub rate limited")
    }
    for (n, (k, _)) in batch.iter().enumerate() {
        let field = format!("r{n}");
        let node = &data["data"][&field];
        let value = if node.is_object() {
            if node["isDisabled"] == true {
                Some(status("disabled"))
            } else if node["isLocked"] == true {
                Some(json!({"status":"blocked","detail":"locked"}))
            } else if canonical(s(&node["url"])).is_some_and(|(x, _)| x != *k) {
                Some(json!({"status":"moved","moved_to":node["url"]}))
            } else {
                Some(status(if node["isArchived"] == true {
                    "archived"
                } else {
                    "ok"
                }))
            }
        } else {
            arr(&data["errors"])
                .iter()
                .find(|e| e["path"][0] == field)
                .and_then(|e| {
                    let msg = s(&e["message"]).to_lowercase();
                    if ["blocked", "dmca", "legal"].iter().any(|p| msg.contains(p)) {
                        Some(json!({"status":"blocked","detail":e["message"]}))
                    } else if e["type"] == "NOT_FOUND" {
                        Some(status("gone"))
                    } else {
                        None
                    }
                })
        };
        if let Some(v) = value {
            out.insert(k.clone(), v);
        }
    }
    Ok(out)
}
fn one(
    c: &Client,
    tc: &Client,
    key: &str,
    url: &str,
    kinds: &BTreeMap<String, String>,
    tokens: &Value,
) -> Result<Option<Value>> {
    let (host, _, _) = parts(key);
    if !host_allowed(host) {
        return Ok(None);
    };
    let kind = kinds.get(host).map(String::as_str).unwrap_or("");
    if ["gitlab", "gitea"].contains(&kind) && key.matches('/').count() >= 2 {
        let path = key.split_once('/').map(|x| x.1).unwrap_or("");
        let api = if kind == "gitlab" {
            format!("https://{host}/api/v4/projects/{}", encode(path))
        } else {
            format!(
                "https://{host}/api/v1/repos/{}",
                path.split('/').take(2).collect::<Vec<_>>().join("/")
            )
        };
        let response = if host == "gitlab.com" {
            token_get(tc, &api, s(&tokens["gitlab"]), "gitlab")?
        } else {
            c.get(&api).send()?
        };
        let code = response.status().as_u16();
        if code != 200 {
            return Ok(classify(code));
        }
        let v = Context::json_response(response)?;
        let name = if kind == "gitlab" {
            s(&v["path_with_namespace"])
        } else {
            s(&v["full_name"])
        };
        let new_url = if kind == "gitlab" {
            s(&v["web_url"])
        } else {
            s(&v["html_url"])
        };
        if !name.is_empty() && !name.eq_ignore_ascii_case(path) && canonical(new_url).is_some() {
            return Ok(Some(json!({"status":"moved","moved_to":new_url})));
        }
        return Ok(Some(status(if v["archived"] == true {
            "archived"
        } else {
            "ok"
        })));
    }
    let mut r = c.head(url).send()?;
    if [405, 501].contains(&r.status().as_u16()) {
        r = c.get(url).send()?
    }
    let code = r.status().as_u16();
    if host == "github.com" && [403, 429].contains(&code) {
        bail!("GitHub rate limited")
    }
    if host == "github.com" && r.status().is_success() {
        if let Some((k, u)) = canonical(r.url().as_str()) {
            if k != key {
                return Ok(Some(json!({"status":"moved","moved_to":u})));
            }
        }
    }
    Ok(classify(code))
}
pub fn check(
    ctx: &Context,
    urls: &BTreeMap<String, String>,
    kinds: &BTreeMap<String, String>,
    tokens: &Value,
) -> Result<Entries> {
    let c = web_client()?;
    let tc = token_client()?;
    let (github, rest): (Vec<_>, Vec<_>) = urls
        .iter()
        .map(|(k, u)| (k.clone(), u.clone()))
        .partition(|(k, _)| k.starts_with("github.com/") && k.matches('/').count() == 2);
    let mut results = Entries::new();
    let token = s(&tokens["github"]);
    if !token.is_empty() {
        for (n, batch) in github.chunks(50).enumerate() {
            match github_batch(&tc, batch, token) {
                Ok(r) => results.extend(r),
                Err(e) => {
                    ctx.say(&e.to_string(), n * 50, urls.len());
                    break;
                }
            }
            ctx.say(
                "GitHub link check",
                ((n + 1) * 50).min(github.len()),
                urls.len(),
            )
        }
    } else {
        // Only two requests at a time; stop as soon as GitHub requests a pause.
        for batch in github.chunks(2) {
            let mut stop = false;
            let r = batch
                .par_iter()
                .map(|(k, u)| (k.clone(), one(&c, &tc, k, u, kinds, tokens)))
                .collect::<Vec<_>>();
            for (k, r) in r {
                match r {
                    Ok(Some(v)) => {
                        results.insert(k, v);
                    }
                    Err(e) if e.to_string().contains("rate limited") => stop = true,
                    _ => {}
                }
            }
            if stop {
                ctx.say(
                    "GitHub requested a pause; remaining links deferred",
                    results.len(),
                    urls.len(),
                );
                break;
            }
        }
    }
    let count = AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(6).build()?;
    let checked = pool.install(|| {
        rest.par_iter()
            .map(|(k, u)| {
                let r = one(&c, &tc, k, u, kinds, tokens);
                let n = count.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 25 == 0 || n == rest.len() {
                    ctx.say("Link check", github.len() + n, urls.len())
                }
                (k.clone(), r)
            })
            .collect::<Vec<_>>()
    });
    let mut unreachable = Vec::new();
    for (k, r) in checked {
        match r {
            Ok(Some(v)) => {
                results.insert(k, v);
            }
            Err(e)
                if e.downcast_ref::<reqwest::Error>()
                    .is_some_and(|e| e.is_timeout() || e.is_connect()) =>
            {
                unreachable.push(k)
            }
            _ => {}
        }
    }
    if !(unreachable.len() >= 10 && unreachable.len() * 2 > rest.len()) {
        for k in unreachable {
            results.insert(k, json!({"status":"suspect","detail":"didn't answer"}));
        }
    } else {
        ctx.say(
            "Network appears offline; no unreachable links recorded",
            1,
            1,
        )
    }
    Ok(results)
}
pub fn discover(ctx: &Context, items: &[Item], old: &Value) -> Result<Value> {
    let mut known = obj(old);
    let hosts = supported(items, old);
    let blocked = regex::Regex::new(
        r"(^|\.)(github\.io|itch\.io|sourceforge\.net|archive\.org|google\.com|youtube\.com|reddit\.com|discord\.gg|discord\.com|twitter\.com|x\.com|moddb\.com|gamebanana\.com|nexusmods\.com|blogspot\.com|wordpress\.com|workers\.dev|pages\.dev|netlify\.app|vercel\.app|surge\.sh|bitbucket\.org|github\.com|gitlab\.com|codeberg\.org|svn\.code\.sf\.net|wikipedia\.org|steamcommunity\.com|patreon\.com|ko-fi\.com)$",
    )?;
    let ask: BTreeSet<_> = items
        .iter()
        .filter(|i| i.source != "quiver" && i.key.matches('/').count() >= 2)
        .map(|i| parts(&i.key).0.to_owned())
        .filter(|h| !hosts.contains_key(h) && !blocked.is_match(h))
        .filter(|h| {
            known.get(h).is_none_or(|v| {
                s(&v["checked"])
                    < (chrono::Local::now().date_naive()
                        - chrono::Duration::days(if v["no_answer"] == true { 1 } else { 30 }))
                    .to_string()
                    .as_str()
            })
        })
        .collect();
    let c = web_client()?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
    let out=pool.install(||ask.par_iter().map(|h|{
        let kind=if !host_allowed(h){Ok(String::new())}else{c.get(format!("https://{h}/api/v1/version")).timeout(Duration::from_secs(8)).send().and_then(|r|r.json::<Value>()).map(|v|{let ver=s(&v["version"]);if ver.is_empty(){String::new()}else if ver.to_lowercase().contains("forgejo")||ver.to_lowercase().contains("+gitea"){"forgejo".into()}else{let f=c.get(format!("https://{h}/api/forgejo/v1/version")).timeout(Duration::from_secs(8)).send().ok().and_then(|r|r.json::<Value>().ok());if f.is_some_and(|v|!s(&v["version"]).is_empty()){"forgejo".into()}else{"gitea".into()}}})};(h.clone(),json!({"kind":kind.as_ref().cloned().unwrap_or_default(),"no_answer":kind.is_err(),"checked":today()}))
    }).collect::<Vec<_>>());
    for (h, v) in out {
        known.insert(h, v);
    }
    ctx.say("Forgejo/Gitea detection complete", 1, 1);
    Ok(json!(known))
}
pub fn replacements(
    key: &str,
    known: &BTreeMap<String, String>,
    states: &Entries,
    tokens: &Value,
    ask: bool,
) -> Vec<Value> {
    let (host, owner, name) = parts(key);
    if name.is_empty() {
        return vec![];
    }
    let mut found = BTreeMap::<String, (u8, Value)>::new();
    let mut add = |url: &str, where_: &str| {
        if let Some((k, url)) = canonical(url) {
            if k == key || states.get(&k).is_some_and(down) {
                return;
            }
            let (h, o, n) = parts(&k);
            let score = if n == name && o == owner {
                3
            } else if o == owner
                && h != host
                && ["github.com", "gitlab.com", "codeberg.org"].contains(&h)
            {
                2
            } else if n == name {
                1
            } else {
                return;
            };
            if found.get(&k).is_none_or(|(v, _)| *v < score) {
                found.insert(k,(score,json!({"url":url,"how":match score{3=>"same owner and name",2=>"same owner",_=>"same name"},"where":where_})));
            }
        }
    };
    for (k, w) in known {
        add(&format!("https://{k}"), w)
    }
    if ask {
        if let Ok(c) = token_client() {
            for (h, kind) in [
                ("github.com", "github"),
                ("gitlab.com", "gitlab"),
                ("codeberg.org", "gitea"),
            ] {
                let token = s(&tokens[kind]);
                if h != host {
                    let url = match kind {
                        "github" => format!("https://api.github.com/repos/{owner}/{name}"),
                        "gitlab" => format!(
                            "https://gitlab.com/api/v4/projects/{}",
                            encode(&format!("{owner}/{name}"))
                        ),
                        _ => format!("https://codeberg.org/api/v1/repos/{owner}/{name}"),
                    };
                    if let Ok(r) = token_get(&c, &url, token, kind) {
                        if r.status().is_success() {
                            if let Ok(v) = Context::json_response(r) {
                                add(first(s(&v["html_url"]), s(&v["web_url"])), h)
                            }
                        }
                    }
                }
                if kind == "github" && token.is_empty() {
                    continue;
                }
                let q = encode(name);
                let url = match kind {
                    "github" => format!(
                        "https://api.github.com/search/repositories?q={q}+in:name&per_page=20"
                    ),
                    "gitlab" => {
                        format!("https://gitlab.com/api/v4/projects?search={q}&per_page=20")
                    }
                    _ => format!("https://codeberg.org/api/v1/repos/search?q={q}&limit=20"),
                };
                if let Ok(r) = token_get(&c, &url, token, kind) {
                    if r.status().is_success() {
                        if let Ok(v) = Context::json_response(r) {
                            let list = match kind {
                                "github" => arr(&v["items"]),
                                "gitlab" => arr(&v),
                                _ => arr(&v["data"]),
                            };
                            for x in list {
                                if first(s(&x["name"]), s(&x["path"])).eq_ignore_ascii_case(name) {
                                    add(first(s(&x["html_url"]), s(&x["web_url"])), h)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = found.into_values().collect::<Vec<_>>();
    out.sort_by(|(a, v), (b, w)| b.cmp(a).then_with(|| s(&v["url"]).cmp(s(&w["url"]))));
    out.into_iter().take(15).map(|(_, v)| v).collect()
}
