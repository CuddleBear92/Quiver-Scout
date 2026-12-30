use crate::{links, model::*, net::*, sources, store::Store, twitter};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Candidate {
    pub key: String,
    pub url: String,
    pub title: String,
    pub game: String,
    pub method: String,
    pub platform: String,
    pub author: String,
    pub added: String,
    pub released: String,
    pub version: String,
    pub pushed: String,
    pub runs_on: String,
    pub stars: i64,
    pub downloads: i64,
    pub players: i64,
    pub score: Option<i64>,
    pub reports: i64,
    pub first_seen: String,
    pub sources: Vec<String>,
    pub pages: BTreeMap<String, String>,
    pub listings: BTreeMap<String, Item>,
    pub in_quiver: Vec<Item>,
    pub same_app: Vec<Item>,
    pub same_game: Vec<Item>,
    pub decision: Option<Value>,
    pub supported_host: bool,
    pub forge: String,
    pub linked_app: Option<Item>,
    pub link: Option<Value>,
}
impl Candidate {
    pub fn tab(&self) -> &str {
        if let Some(d) = &self.decision {
            return match s(&d["list"]) {
                "waiting" => "waiting",
                "blacklist" => "blacklist",
                "linked" => "linked",
                _ => "missing",
            };
        }
        if !self.in_quiver.is_empty() {
            return "in_quiver";
        }
        if self.link.as_ref().is_some_and(links::down) {
            "taken"
        } else if self.supported_host {
            "missing"
        } else {
            "other"
        }
    }
}
pub fn apply_live(items: Vec<Item>, live: &Value) -> Vec<Item> {
    items
        .into_iter()
        .filter_map(|mut i| {
            let v = &live[&i.slug];
            if v["archived"] == true {
                return None;
            }
            if let Some((k, u)) = canonical(s(&v["url"])) {
                if i.key != k {
                    i.key = k;
                    i.url = u;
                    i.extra.insert("provider".into(), v["provider"].clone());
                    i.extra.insert("live".into(), json!(true));
                }
            }
            Some(i)
        })
        .collect()
}
pub fn compare(store: &Store) -> Result<(Vec<Candidate>, Vec<Item>, Entries)> {
    let settings = store.settings()?;
    let mut items = store.items()?;
    items.retain(|i| {
        settings["include_clones"] == true || i.extra.get("clone") != Some(&json!(true))
    });
    for i in &mut items {
        i.tidy()
    }
    let q = apply_live(
        items
            .iter()
            .filter(|i| i.source == "quiver")
            .cloned()
            .collect(),
        &store.meta("quiver_live")?,
    );
    let seen = store.seen()?;
    let decisions = store.entries("decisions")?;
    let states = store.link_states()?;
    let forges = store.meta("forges")?;
    let hosts = links::supported(&q, &forges);
    let mut by_key: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut by_app = by_key.clone();
    let mut by_game = by_key.clone();
    let mut by_slug = BTreeMap::new();
    for (n, i) in q.iter().enumerate() {
        by_slug.insert(i.slug.clone(), n);
        for k in aliases(&i.key) {
            by_key.entry(k).or_default().push(n);
        }
        for k in app_names(&i.title, &i.key) {
            by_app.entry(k).or_default().push(n);
        }
        for g in i.game.split("; ").map(normalized).filter(|g| !g.is_empty()) {
            by_game.entry(g).or_default().push(n);
        }
    }
    let mut merged = BTreeMap::<String, Candidate>::new();
    items.sort_by_key(|i| SOURCES.iter().position(|x| *x == i.source).unwrap_or(99));
    for i in items
        .into_iter()
        .filter(|i| i.source != "quiver" && !i.key.is_empty())
    {
        let c = merged.entry(i.key.clone()).or_insert_with(|| Candidate {
            key: i.key.clone(),
            url: i.url.clone(),
            first_seen: seen.get(&i.key).cloned().unwrap_or_default(),
            ..Default::default()
        });
        if !c.sources.contains(&i.source) {
            c.sources.push(i.source.clone());
            c.listings.insert(i.source.clone(), i.clone());
        }
        if !i.page.is_empty() {
            c.pages.entry(i.source.clone()).or_insert(i.page.clone());
        }
        for (target, value) in [
            (&mut c.title, &i.title),
            (&mut c.game, &i.game),
            (&mut c.method, &i.method),
            (&mut c.platform, &i.platform),
            (&mut c.author, &i.author),
        ] {
            if target.is_empty() {
                *target = value.clone()
            }
        }
        if !i.added.is_empty() && (c.added.is_empty() || i.added < c.added) {
            c.added = i.added.clone()
        }
        if i.released > c.released {
            c.released = i.released.clone();
            c.version = i.version.clone()
        }
        if i.pushed > c.pushed {
            c.pushed = i.pushed.clone()
        }
        for (k, v) in [
            ("stars", &mut c.stars),
            ("downloads", &mut c.downloads),
            ("players", &mut c.players),
        ] {
            *v = (*v).max(
                i.extra
                    .get(k)
                    .map(|v| v.as_i64().or_else(|| s(v).parse().ok()).unwrap_or(0))
                    .unwrap_or(0),
            )
        }
        let reports = i.extra.get("reports").and_then(Value::as_i64).unwrap_or(0);
        if reports > c.reports {
            c.reports = reports;
            c.score = i
                .extra
                .get("score")
                .and_then(|v| v.as_f64())
                .map(|n| n.round() as i64)
        }
        c.runs_on = named(
            "platforms",
            &format!(
                "{}, {}, {}",
                c.runs_on,
                i.extra.get("runs_on").map(s).unwrap_or(""),
                i.extra.get("builds").map(s).unwrap_or("")
            ),
        );
    }
    for (k, d) in &decisions {
        merged.entry(k.clone()).or_insert_with(|| Candidate {
            key: k.clone(),
            url: strv(&d["url"]),
            title: strv(&d["title"]),
            game: strv(&d["game"]),
            first_seen: seen.get(k).cloned().unwrap_or_default(),
            ..Default::default()
        });
    }
    for c in merged.values_mut() {
        c.link = states.get(&c.key).cloned();
        let mut keys = aliases(&c.key);
        if let Some(l) = &c.link {
            if l["status"] == "moved" {
                if let Some((k, _)) = canonical(s(&l["moved_to"])) {
                    keys.extend(aliases(&k));
                }
            }
        }
        let idx: BTreeSet<_> = keys
            .iter()
            .flat_map(|k| by_key.get(k).into_iter().flatten().copied())
            .collect();
        c.in_quiver = idx.iter().map(|n| q[*n].clone()).collect();
        if c.in_quiver.is_empty() {
            let mut names = app_names(&c.title, &c.key);
            for i in c.listings.values() {
                names.extend(app_names(&i.title, &i.key))
            }
            let made = creators(
                &c.key,
                std::iter::once(c.author.clone())
                    .chain(c.listings.values().map(|i| i.author.clone())),
            );
            let named: BTreeSet<_> = names
                .iter()
                .flat_map(|k| by_app.get(k).into_iter().flatten().copied())
                .collect();
            c.same_app = named
                .iter()
                .map(|n| &q[*n])
                .filter(|i| !made.is_disjoint(&creators(&i.key, [i.author.clone()])))
                .cloned()
                .collect();
            c.same_game = by_game
                .get(&normalized(&c.game))
                .into_iter()
                .flatten()
                .map(|n| q[*n].clone())
                .collect();
        }
        c.decision = decisions.get(&c.key).cloned();
        if let Some(d) = &c.decision {
            if d["list"] == "linked" {
                if let Some(n) = by_slug.get(s(&d["quiver"])) {
                    c.linked_app = Some(q[*n].clone());
                    if !c.in_quiver.contains(&q[*n]) {
                        c.in_quiver.insert(0, q[*n].clone())
                    }
                }
            }
        }
        let host = c.key.split('/').next().unwrap_or("");
        c.supported_host = hosts.contains_key(host);
        c.forge = strv(&forges[host]["kind"]);
    }
    let mut candidates = merged.into_values().collect::<Vec<_>>();
    candidates.sort_by_cached_key(|i| first(&i.game, &i.title).to_lowercase());
    Ok((candidates, q, states))
}
pub fn snapshot(store: &Store) -> Result<Value> {
    let (rows, quiver, links) = compare(store)?;
    let stats = store.meta("refresh")?;
    let mut also_on = BTreeMap::<String, BTreeSet<String>>::new();
    for r in &rows {
        for q in &r.in_quiver {
            also_on
                .entry(q.slug.clone())
                .or_default()
                .extend(r.sources.clone());
        }
    }
    let q: Vec<_> = quiver
        .iter()
        .map(|i| {
            let mut v = serde_json::to_value(i).unwrap();
            v["link"] = links.get(&i.key).cloned().unwrap_or_default();
            v["also_on"] = json!(also_on.get(&i.slug).cloned().unwrap_or_default());
            v
        })
        .collect();
    let rows = rows
        .iter()
        .map(|r| {
            let mut v = serde_json::to_value(r).unwrap();
            v["tab"] = json!(r.tab());
            v["is_new"] = json!(
                !r.first_seen.is_empty()
                    && r.first_seen != "initial"
                    && r.first_seen == s(&stats["refreshed_at"])
            );
            v
        })
        .collect::<Vec<_>>();
    let mut posts = store
        .pages("twitter")?
        .into_values()
        .map(|x| x["data"].clone())
        .filter(Value::is_object)
        .collect::<Vec<_>>();
    posts.sort_by(|a, b| {
        s(&b["time"])
            .cmp(s(&a["time"]))
            .then_with(|| s(&b["id"]).cmp(s(&a["id"])))
    });
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"rows":rows,"quiver":q,"settings":store.settings()?,"stats":stats,"logs":store.meta("log")?,"twitter":{"accounts":store.meta("twitter_status")?,"posts":posts},"data_dir":store.dir.to_string_lossy()}),
    )
}
pub fn refresh(ctx: &Context) -> Result<Value> {
    let settings = ctx.store.settings()?;
    let old = ctx.store.meta("refresh")?;
    let at = now();
    let mut errors = Vec::new();
    let mut status = serde_json::Map::new();
    let mut log = Vec::new();
    for name in SOURCES {
        if name != "quiver" && settings["sources"][name] == false {
            continue;
        }
        let start = std::time::Instant::now();
        match sources::fetch(ctx, name, &settings) {
            Ok(items) => {
                ctx.store.replace_items(name, &items)?;
                status.insert(
                    name.into(),
                    json!({"count":items.len(),"seconds":start.elapsed().as_secs_f64()}),
                );
                log.push(format!("{name}: {} items", items.len()));
            }
            Err(e) => {
                let m = format!("{name}: {e}");
                ctx.say(&m, 1, 1);
                errors.push(m.clone());
                log.push(m.clone());
                status.insert(name.into(), json!({"error":m}));
            }
        }
    }
    if let Ok(f) = links::discover(ctx, &ctx.store.items()?, &ctx.store.meta("forges")?) {
        ctx.store.set_meta("forges", &f)?
    }
    let before = ctx.store.seen()?;
    let initial = before.is_empty();
    let new: BTreeMap<_, _> = ctx
        .store
        .items()?
        .into_iter()
        .filter(|i| i.source != "quiver" && !before.contains_key(&i.key))
        .map(|i| {
            (
                i.key,
                if initial {
                    "initial".into()
                } else {
                    at.clone()
                },
            )
        })
        .collect();
    ctx.store.add_seen(&new)?;
    let mut result = json!({"refreshed_at":at,"previous_refresh":old["refreshed_at"],"errors":errors,"sources":status,"new":if initial{0}else{new.len()}});
    ctx.store.set_meta("refresh", &result)?;
    ctx.store.set_meta("log", &json!(log))?;
    if settings["check_links"] != false && !s(&ctx.store.tokens()?["github"]).is_empty() {
        match check_links(ctx, &json!({})) {
            Ok(v) => result["links"] = v,
            Err(e) => ctx.say(&format!("Link check failed: {e}"), 1, 1),
        }
    } else {
        if let Ok(v) = live_check(ctx, &[]) {
            result["live"] = v
        }
    }
    ctx.store.set_meta("refresh", &result)?;
    ctx.say("Done", 1, 1);
    Ok(result)
}
pub fn decision(store: &Store, p: &Value) -> Result<Value> {
    let keys = strings(&p["keys"]);
    let kind = s(&p["kind"]);
    if !["waiting", "blacklist", "linked", "clear"].contains(&kind) {
        bail!("Unknown decision")
    }
    let (rows, q, _) = compare(store)?;
    let mut entries = store.entries("decisions")?;
    let by = store.settings()?["your_name"].clone();
    let mut changed = 0;
    for k in keys {
        if kind == "clear" {
            if entries.remove(&k).is_some() {
                changed += 1
            }
            continue;
        }
        if let Some(r) = rows.iter().find(|r| r.key == k) {
            let mut v = json!({"list":kind,"title":r.title,"game":r.game,"url":r.url,"note":s(&p["note"]),"date":today()});
            if kind == "waiting" {
                v["reason"] = json!(first(s(&p["reason"]), "other"))
            } else if !s(&p["reason"]).is_empty() {
                v["reason"] = p["reason"].clone()
            }
            if !s(&by).is_empty() {
                v["by"] = by.clone()
            }
            if kind == "linked" {
                let app = q
                    .iter()
                    .find(|i| i.slug == s(&p["app_slug"]) || i.key == s(&p["app_key"]))
                    .ok_or_else(|| anyhow::anyhow!("Select a Quiver app"))?;
                v["quiver"] = json!(app.slug);
                v["quiver_title"] = json!(app.title)
            }
            entries.insert(k, v);
            changed += 1;
        }
    }
    if changed > 0 {
        store.save_entries("decisions", &entries)?
    }
    Ok(json!({"changed":changed}))
}
pub fn live_check(ctx: &Context, requested: &[String]) -> Result<Value> {
    let items = ctx
        .store
        .items()?
        .into_iter()
        .filter(|i| i.source == "quiver")
        .collect::<Vec<_>>();
    let mut live = obj(&ctx.store.meta("quiver_live")?);
    live.retain(|k, _| items.iter().any(|i| i.slug == *k));
    let states = ctx.store.link_states()?;
    let mut slugs: BTreeSet<String> = if requested.is_empty() {
        apply_live(items.clone(), &json!(live))
            .iter()
            .filter(|i| states.get(&i.key).is_some_and(links::down))
            .map(|i| i.slug.clone())
            .collect()
    } else {
        items
            .iter()
            .filter(|i| requested.contains(&i.slug) || requested.contains(&i.key))
            .map(|i| i.slug.clone())
            .collect()
    };
    if requested.is_empty() {
        slugs.extend(
            live.iter()
                .filter(|(_, v)| v["archived"] == true)
                .map(|(k, _)| k.clone()),
        )
    }
    let (mut checked, mut archived, mut changed) = (0, 0, 0);
    for (n, slug) in slugs.iter().enumerate() {
        ctx.say("Checking live Quiver apps", n, slugs.len());
        let url = format!("{}/apps/{}", sources::LIVE, encode(slug));
        if let Ok(r) = ctx.request(&url, Default::default(), 2) {
            if r.status().as_u16() == 404 {
                live.insert(slug.clone(), json!({"archived":true,"checked":today()}));
                archived += 1;
                checked += 1
            } else if r.status().is_success() {
                if let Ok(v) = Context::json_response(r) {
                    let project = &v["project"];
                    if let Some((k, u)) = canonical(&provider(
                        s(&project["provider"]),
                        s(&project["repository"]),
                        s(&project["host"]),
                    )) {
                        checked += 1;
                        if items
                            .iter()
                            .find(|i| i.slug == *slug)
                            .is_some_and(|i| i.key != k)
                        {
                            live.insert(
                                slug.clone(),
                                json!({"url":u,"provider":project["provider"],"checked":today()}),
                            );
                            changed += 1
                        } else {
                            live.remove(slug);
                        }
                    }
                }
            }
        }
    }
    ctx.store.set_meta("quiver_live", &json!(live))?;
    Ok(json!({"checked":checked,"archived":archived,"changed":changed}))
}
fn share_links(store: &Store, updates: &Entries, urls: &BTreeMap<String, String>) -> Result<()> {
    let mut shared = store.entries("taken-down")?;
    let by = store.settings()?["your_name"].clone();
    for (k, v) in updates {
        if links::down(v) || v["status"] == "moved" {
            let mut v = v.clone();
            v["url"] = json!(urls.get(k).cloned().unwrap_or_default());
            if !s(&by).is_empty() {
                v["by"] = by.clone()
            }
            shared.insert(k.clone(), v);
        } else if ["ok", "archived"].contains(&s(&v["status"])) {
            shared.remove(k);
        }
    }
    store.save_entries("taken-down", &shared)
}
pub fn find_replacements(ctx: &Context, keys: &[String], ask: bool) -> Result<usize> {
    let mut state = ctx.store.link_states()?;
    let tokens = ctx.store.tokens()?;
    let mut known = BTreeMap::new();
    let mut urls = BTreeMap::new();
    for i in ctx.store.items()? {
        known
            .entry(i.key.clone())
            .and_modify(|s: &mut String| {
                if !s.contains(&i.source) {
                    s.push_str(", ");
                    s.push_str(&i.source)
                }
            })
            .or_insert(i.source);
        urls.insert(i.key, i.url);
    }
    let mut changed = Entries::new();
    let mut hits = 0;
    for (n, key) in keys.iter().enumerate() {
        let found = links::replacements(key, &known, &state, &tokens, ask);
        if !found.is_empty() {
            hits += 1
        }
        if let Some(v) = state.get_mut(key) {
            v["replacements"] = json!(found);
            v["replacements_checked"] = json!(today());
            changed.insert(key.clone(), v.clone());
        }
        ctx.say("Looking for possible replacements", n + 1, keys.len());
    }
    ctx.store.save_links(&changed)?;
    share_links(&ctx.store, &changed, &urls)?;
    Ok(hits)
}
pub fn check_links(ctx: &Context, p: &Value) -> Result<Value> {
    let items = ctx.store.items()?;
    let mut urls: BTreeMap<_, _> = items
        .iter()
        .filter(|i| !i.key.is_empty())
        .map(|i| (i.key.clone(), i.url.clone()))
        .collect();
    for (k, d) in ctx.store.entries("decisions")? {
        urls.entry(k).or_insert(strv(&d["url"]));
    }
    let state = ctx.store.link_states()?;
    let keys = strings(&p["keys"]);
    let todo = urls
        .iter()
        .filter(|(k, u)| {
            !u.is_empty()
                && (if !keys.is_empty() {
                    keys.contains(k)
                } else if p["taken_only"] == true {
                    state
                        .get(*k)
                        .is_some_and(|v| links::down(v) || v["status"] == "suspect")
                } else {
                    p["all"] == true || links::due(state.get(*k).unwrap_or(&Value::Null))
                })
        })
        .map(|(k, u)| (k.clone(), u.clone()))
        .collect();
    let found = links::check(
        ctx,
        &todo,
        &links::supported(&items, &ctx.store.meta("forges")?),
        &ctx.store.tokens()?,
    )?;
    let updates: Entries = found
        .into_iter()
        .map(|(k, r)| {
            let v = links::merge(state.get(&k).unwrap_or(&Value::Null), r, &today());
            (k, v)
        })
        .collect();
    ctx.store.save_links(&updates)?;
    share_links(&ctx.store, &updates, &urls)?;
    let live = live_check(ctx, &[])?;
    let current = ctx.store.link_states()?;
    let q: BTreeSet<_> = apply_live(
        items.into_iter().filter(|i| i.source == "quiver").collect(),
        &ctx.store.meta("quiver_live")?,
    )
    .into_iter()
    .map(|i| i.key)
    .collect();
    let ask = current
        .iter()
        .filter(|(k, v)| {
            q.contains(*k) && links::down(v) && s(&v["replacements_checked"]) < today().as_str()
        })
        .map(|(k, _)| k.clone())
        .collect::<Vec<_>>();
    let data = updates
        .iter()
        .filter(|(k, v)| !q.contains(*k) && links::down(v))
        .map(|(k, _)| k.clone())
        .collect::<Vec<_>>();
    let replacements = find_replacements(ctx, &ask, true)? + find_replacements(ctx, &data, false)?;
    let mut counts = BTreeMap::<String, usize>::new();
    for v in updates.values() {
        *counts.entry(strv(&v["status"])).or_default() += 1
    }
    Ok(json!({"checked":updates.len(),"counts":counts,"live":live,"replacements":replacements}))
}
pub fn twitter_account(store: &Store, p: &Value) -> Result<Value> {
    let name =
        twitter::handle(s(&p["account"])).ok_or_else(|| anyhow::anyhow!("Invalid X account"))?;
    let mut settings = store.settings()?;
    let mut accounts = strings(&settings["twitter_accounts"]);
    let mut status = obj(&store.meta("twitter_status")?);
    match s(&p["action"]) {
        "add" => {
            if !accounts.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
                accounts.push(name.clone())
            }
        }
        "remove" | "unfollow" => {
            accounts.retain(|a| !a.eq_ignore_ascii_case(&name));
            status.retain(|a, _| !a.eq_ignore_ascii_case(&name));
            let mut cache = store.pages("twitter")?;
            cache.retain(|_, e| !s(&e["data"]["account"]).eq_ignore_ascii_case(&name));
            store.save_pages("twitter", &cache)?;
            store.replace_items("twitter", &twitter::items(&cache))?;
        }
        "restart" | "reread" => {
            let st = status.entry(name.clone()).or_insert(json!({}));
            st["restart"] = json!(true);
        }
        _ => bail!("Unknown action"),
    };
    settings["twitter_accounts"] = json!(accounts);
    store.save_settings(&settings)?;
    store.set_meta("twitter_status", &json!(status))?;
    Ok(json!({"ok":true}))
}
pub fn export(store: &Store, p: &Value) -> Result<Value> {
    let kind = s(&p["kind"]);
    let path = std::path::Path::new(s(&p["path"]));
    if s(&p["path"]).is_empty() {
        bail!("Select an export file")
    }
    if ["decisions", "taken-down"].contains(&kind) {
        let entries = store.entries(kind)?;
        let field = if kind == "decisions" {
            "decisions"
        } else {
            "links"
        };
        crate::store::write_json(path, &json!({"version":1,(field):entries}))?;
        return Ok(json!({"count":entries.len()}));
    }
    let (mut rows, mut q, states) = compare(store)?;
    let keys = strings(&p["keys"]);
    let selection = kind == "view" && p.get("keys").is_some();
    if selection {
        let ranks: BTreeMap<_, _> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        rows.sort_by_key(|r| ranks.get(r.key.as_str()).copied().unwrap_or(usize::MAX));
        q.sort_by_key(|r| {
            ranks
                .get(r.slug.as_str())
                .or_else(|| ranks.get(r.key.as_str()))
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    let refreshed = strv(&store.meta("refresh")?["refreshed_at"]);
    let new_only = p["new_only"] == true;
    let mut w = csv::Writer::from_path(path)?;
    let mut n = 0;
    let tab = s(&p["tab"]);
    if kind == "view" && tab == "twitter" {
        w.write_record([
            "posted", "account", "game", "status", "post", "likes", "views", "url",
        ])?;
        for row in arr(&p["rows"]) {
            w.write_record([
                first(s(&row["posted"]), s(&row["date"])).to_owned(),
                strv(&row["account"]),
                strv(&row["game"]),
                strv(&row["status"]),
                first(s(&row["post"]), s(&row["text"])).to_owned(),
                strv(&row["likes"]),
                strv(&row["views"]),
                strv(&row["url"]),
            ])?;
            n += 1;
        }
        w.flush()?;
        return Ok(json!({"count":n}));
    }
    if kind == "quiver"
        || (kind == "view"
            && [
                "quiver",
                "qdown",
                "in_quiver",
                "quiver_down",
                "down_in_quiver",
            ]
            .contains(&tab))
    {
        w.write_record([
            "title",
            "game",
            "url",
            "provider",
            "slug",
            "developer",
            "type",
            "added",
            "latest_release",
            "version",
            "quiver_page",
            "link",
            "link_checked",
            "moved_to",
        ])?;
        for i in q
            .iter()
            .filter(|i| !selection || keys.contains(&i.key) || keys.contains(&i.slug))
        {
            let l = states.get(&i.key).unwrap_or(&Value::Null);
            w.write_record([
                i.title.as_str(),
                &i.game,
                &i.url,
                i.extra.get("provider").map(s).unwrap_or(""),
                &i.slug,
                &i.author,
                &i.method,
                &i.added,
                &i.released,
                &i.version,
                &i.page,
                s(&l["status"]),
                s(&l["checked"]),
                s(&l["moved_to"]),
            ])?;
            n += 1
        }
    } else {
        let mut columns = vec![
            "title",
            "game",
            "url",
            "host",
            "sources",
            "method",
            "platform",
            "author",
            "listed_since",
            "latest_release",
            "version",
            "last_push",
            "first_seen",
            "status",
            "reason",
            "note",
            "quiver_apps_with_same_name",
            "quiver_apps_for_same_game",
            "link",
            "link_checked",
            "moved_to",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        columns.extend(SOURCES.iter().skip(1).map(|x| format!("{x}_page")));
        w.write_record(columns)?;
        let reasons: Value = serde_json::from_str(include_str!("../assets/reasons.json"))?;
        for i in rows.iter().filter(|i| {
            (!selection || keys.contains(&i.key))
                && (if kind == "all" {
                    !i.sources.is_empty()
                } else {
                    tab.is_empty() || i.tab() == tab
                })
                && (!new_only || i.first_seen == refreshed)
        }) {
            let d = i.decision.as_ref().unwrap_or(&Value::Null);
            let l = i.link.as_ref().unwrap_or(&Value::Null);
            let reason = first(s(&reasons[s(&d["list"])][s(&d["reason"])]), s(&d["reason"]));
            let mut values = vec![
                i.title.clone(),
                i.game.clone(),
                i.url.clone(),
                i.key.split('/').next().unwrap_or("").into(),
                i.sources.join(", "),
                i.method.clone(),
                i.platform.clone(),
                i.author.clone(),
                i.added.clone(),
                i.released.clone(),
                i.version.clone(),
                i.pushed.clone(),
                if i.first_seen == "initial" {
                    String::new()
                } else {
                    i.first_seen.clone()
                },
                match i.tab() {
                    "in_quiver" => "in quiver",
                    "taken" => "taken down",
                    "other" => "other site",
                    x => x,
                }
                .into(),
                reason.into(),
                strv(&d["note"]),
                i.same_app
                    .iter()
                    .map(|q| q.title.clone())
                    .collect::<Vec<_>>()
                    .join("; "),
                i.same_game
                    .iter()
                    .map(|q| q.title.clone())
                    .collect::<Vec<_>>()
                    .join("; "),
                strv(&l["status"]),
                strv(&l["checked"]),
                strv(&l["moved_to"]),
            ];
            values.extend(
                SOURCES
                    .iter()
                    .skip(1)
                    .map(|x| i.pages.get(*x).cloned().unwrap_or_default()),
            );
            w.write_record(values)?;
            n += 1
        }
    }
    w.flush()?;
    Ok(json!({"count":n}))
}
