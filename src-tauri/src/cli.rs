use crate::{
    engine,
    model::*,
    net::Context,
    sources,
    store::{default_dir, Store},
};
use anyhow::{bail, Result};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
pub fn split_args() -> (PathBuf, Vec<String>) {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut dir = default_dir();
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        if i + 1 < args.len() {
            dir = PathBuf::from(args.remove(i + 1));
            args.remove(i);
        }
    }
    (dir, args)
}
pub fn run(dir: PathBuf, args: &[String]) -> Result<i32> {
    if args.iter().any(|x| x == "--version") {
        println!("Quiver Scout {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    if args.is_empty() || args.iter().any(|x| x == "--help") {
        println!("Quiver Scout [--data-dir DIR] gui|refresh [--full]|check-links [--all]|quiver-csv [FILE]|missing [FILE] [--list missing|other|taken|waiting|blacklist|all] [--refresh] [--new-only]|import FILE|export decisions|taken-down FILE");
        return Ok(0);
    }
    let st = Store::open(dir)?;
    let ctx = Context::new(
        st.clone(),
        args.contains(&"--full".into()),
        Arc::new(|msg, _, _| eprintln!("{msg}")),
    )?;
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let flag = |f: &str| args.iter().any(|s| s == f);
    let arg = |n: usize| args.get(n).map(String::as_str);
    let output = |default: &str| {
        args.iter()
            .skip(1)
            .take_while(|x| !x.starts_with("--"))
            .next()
            .cloned()
            .unwrap_or(default.into())
    };
    let result = match cmd {
        "refresh" => {
            let v = engine::refresh(&ctx)?;
            println!("{}", v);
            return Ok(if arr(&v["errors"]).is_empty() { 0 } else { 1 });
        }
        "check-links" => engine::check_links(&ctx, &json!({"all":flag("--all")}))?,
        "import" => st.import(std::path::Path::new(
            arg(1).ok_or_else(|| anyhow::anyhow!("Missing input path"))?,
        ))?,
        "export" => engine::export(
            &st,
            &json!({"kind":arg(1).ok_or_else(||anyhow::anyhow!("Missing kind"))?,"path":arg(2).ok_or_else(||anyhow::anyhow!("Missing output path"))?}),
        )?,
        "quiver-csv" => {
            let settings = st.settings()?;
            let rows = sources::fetch(&ctx, "quiver", &settings)?;
            st.replace_items("quiver", &rows)?;
            engine::export(
                &st,
                &json!({"kind":"quiver","path":output("quiver-catalog.csv")}),
            )?
        }
        "missing" => {
            if flag("--refresh") || st.meta("refresh")?.get("refreshed_at").is_none() {
                engine::refresh(&ctx)?;
            }
            let list = if flag("--all") {
                "all"
            } else {
                args.iter()
                    .position(|a| a == "--list")
                    .and_then(|i| arg(i + 1))
                    .unwrap_or("missing")
            };
            if !["missing", "other", "taken", "waiting", "blacklist", "all"].contains(&list) {
                bail!("Invalid list")
            }
            engine::export(
                &st,
                &json!({"kind":if list=="all"{"all"}else{"view"},"path":output("missing.csv"),"tab":list,"new_only":flag("--new-only")}),
            )?
        }
        _ => bail!("Unknown command {cmd}"),
    };
    println!("{result}");
    Ok(0)
}
