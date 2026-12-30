use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
use url::Url;

pub const SOURCES: [&str; 9] = [
    "quiver",
    "recomplauncher",
    "decompbuddy",
    "unbaked",
    "playported",
    "osgameclones",
    "clonedgames",
    "trilarion",
    "twitter",
];
pub const GITEA: [&str; 5] = [
    "codeberg.org",
    "gitea.com",
    "git.ryujinx.app",
    "git.eden-emu.dev",
    "try.gitea.io",
];
pub fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub fn strv(v: &Value) -> String {
    if let Some(x) = v.as_str() {
        x.to_owned()
    } else if v.is_number() {
        v.to_string()
    } else {
        String::new()
    }
}
pub fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}
pub fn strings(v: &Value) -> Vec<String> {
    arr(v).iter().map(strv).filter(|x| !x.is_empty()).collect()
}
pub fn first<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() {
        b
    } else {
        a
    }
}
pub fn day(v: &Value) -> String {
    if let Some(n) = v.as_i64() {
        if n != 0 {
            return DateTime::<Utc>::from_timestamp_millis(n)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
        }
    }
    s(v).chars().take(10).collect()
}
pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
pub fn canonical(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let u = Url::parse(&if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    })
    .ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some()
    {
        return None;
    }
    let host = u.host_str()?.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let host = if host == "raw.githubusercontent.com" {
        "github.com"
    } else {
        host
    };
    let mut parts: Vec<_> = u.path_segments()?.filter(|x| !x.is_empty()).collect();
    if [
        "github.com",
        "bitbucket.org",
        "codeberg.org",
        "sourcehut.org",
        "git.sr.ht",
    ]
    .contains(&host)
        || host.ends_with(".github.com")
    {
        parts.truncate(2)
    } else {
        if let Some((n, _)) = parts.iter().enumerate().skip(2).find(|(_, p)| {
            [
                "-",
                "tree",
                "blob",
                "src",
                "raw",
                "releases",
                "release",
                "tags",
                "tag",
                "issues",
                "pulls",
                "pull",
                "merge_requests",
                "wiki",
                "wikis",
                "actions",
                "commits",
                "commit",
                "branches",
                "archive",
                "packages",
                "pipelines",
                "jobs",
                "activity",
                "milestones",
                "labels",
                "projects",
                "discussions",
                "security",
                "settings",
            ]
            .contains(&p.to_ascii_lowercase().as_str())
        }) {
            parts.truncate(n)
        }
    }
    if let Some(last) = parts.last_mut() {
        if last.to_ascii_lowercase().ends_with(".git") {
            *last = &last[..last.len() - 4]
        }
    }
    let clean = format!("https://{host}/{}", parts.join("/"))
        .trim_end_matches('/')
        .to_owned();
    Some((clean[8..].to_lowercase(), clean))
}
pub fn provider(p: &str, repo: &str, host: &str) -> String {
    if repo.contains("://") {
        return repo.trim().to_owned();
    }
    let h = if host.is_empty() {
        match p {
            "github" => "github.com",
            "gitlab" => "gitlab.com",
            "bitbucket" => "bitbucket.org",
            "codeberg" => "codeberg.org",
            _ => "",
        }
    } else {
        host
    };
    if h.is_empty() {
        repo.to_owned()
    } else {
        format!("https://{h}/{}", repo.trim_matches('/'))
    }
}
pub fn aliases(key: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([key.to_string()]);
    if let Some((owner, path)) = key.split_once(".github.io/") {
        if !owner.contains('/') {
            if let Some(repo) = path.split('/').next() {
                out.insert(format!("github.com/{owner}/{repo}"));
            }
        }
    }
    out
}
static PARENS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(.*?\)").unwrap());
fn norm(x: &str) -> String {
    x.to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}
pub fn normalized(x: &str) -> String {
    norm(&PARENS.replace_all(&x.replace('&', "and"), ""))
}
pub fn app_names(title: &str, key: &str) -> BTreeSet<String> {
    [
        title,
        if key.matches('/').count() >= 2 {
            key.rsplit('/').next().unwrap_or("")
        } else {
            ""
        },
    ]
    .into_iter()
    .map(normalized)
    .filter(|n| {
        n.len() >= 5
            && ![
                "recomp",
                "decomp",
                "port",
                "pcport",
                "game",
                "games",
                "src",
                "source",
                "code",
                "main",
                "master",
                "recompiled",
                "decompiled",
                "decompilation",
                "recompilation",
                "remake",
                "native",
                "pc",
                "android",
                "nativeport",
                "staticrecomp",
                "project",
                "release",
                "releases",
                "build",
                "engine",
                "client",
            ]
            .contains(&n.as_str())
    })
    .collect()
}
pub fn creators(key: &str, authors: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    std::iter::once(key.split('/').nth(1).unwrap_or("").to_owned())
        .chain(authors)
        .map(|v| normalized(&v))
        .filter(|v| !v.is_empty())
        .collect()
}
static NAMES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/names.json")).unwrap());
static NAME_INDEX: LazyLock<BTreeMap<String, BTreeMap<String, String>>> = LazyLock::new(|| {
    let mut out = BTreeMap::new();
    for (kind, m) in NAMES.as_object().unwrap() {
        let mut map = BTreeMap::new();
        for (canonical, options) in m.as_object().unwrap() {
            map.insert(norm(canonical), canonical.clone());
            for option in arr(options) {
                map.insert(norm(s(option)), canonical.clone());
            }
        }
        out.insert(kind.clone(), map);
    }
    out
});
pub fn named(kind: &str, text: &str) -> String {
    let mut result = Vec::new();
    for p in text.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        let n = norm(p);
        let found = NAME_INDEX.get(kind).and_then(|m| m.get(&n)).cloned();
        let value = found.unwrap_or_else(|| {
            if p.chars().all(|c| !c.is_uppercase()) || kind == "methods" {
                if p.len() <= 4 && kind == "platforms" {
                    p.to_uppercase()
                } else {
                    let mut it = p.chars();
                    it.next()
                        .map(|c| c.to_uppercase().to_string() + it.as_str())
                        .unwrap_or_default()
                }
            } else {
                p.to_owned()
            }
        });
        if !result.contains(&value) {
            result.push(value)
        }
    }
    result.join(", ")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub source: String,
    pub key: String,
    pub url: String,
    pub title: String,
    pub game: String,
    pub page: String,
    pub method: String,
    pub platform: String,
    pub author: String,
    pub added: String,
    pub released: String,
    pub version: String,
    pub pushed: String,
    pub slug: String,
    pub extra: Map<String, Value>,
}
impl Item {
    pub fn new(source: &str, url: &str) -> Self {
        let (key, url) = canonical(url).unwrap_or_default();
        Self {
            source: source.into(),
            key,
            url,
            ..Default::default()
        }
    }
    pub fn tidy(&mut self) {
        self.platform = named("platforms", &self.platform);
        self.method = named("methods", &self.method);
        self.added = self.added.chars().take(10).collect();
        self.released = self.released.chars().take(10).collect();
        self.pushed = self.pushed.chars().take(10).collect()
    }
}
pub type Entries = BTreeMap<String, Value>;
