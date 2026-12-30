use crate::{engine, model::*, net::Context, store::Store, updater};
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
#[derive(Clone)]
struct AppState {
    store: Store,
    busy: Arc<AtomicBool>,
}
struct Guard(Arc<AtomicBool>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release)
    }
}
impl AppState {
    fn guard(&self) -> Result<Guard, String> {
        if self.busy.swap(true, Ordering::AcqRel) {
            Err("Another operation is running. Try again when it finishes.".into())
        } else {
            Ok(Guard(self.busy.clone()))
        }
    }
}
fn action(app: AppHandle, state: AppState, action: &str, p: &Value) -> Result<Value> {
    let store = &state.store;
    let ctx = || {
        let a = app.clone();
        Context::new(
            store.clone(),
            p["full"] == true,
            Arc::new(move |message, done, total| {
                let _ = a.emit(
                    "scout-progress",
                    json!({"message":message,"done":done,"total":total}),
                );
            }),
        )
    };
    match action {
        "snapshot" => engine::snapshot(store),
        "refresh" => engine::refresh(&ctx()?),
        "check_links" => engine::check_links(&ctx()?, p),
        "live_check" => {
            let mut keys = strings(&p["keys"]);
            keys.extend(strings(&p["slugs"]));
            engine::live_check(&ctx()?, &keys)
        }
        "replacements" => {
            Ok(json!({"count":engine::find_replacements(&ctx()?,&strings(&p["keys"]),true)?}))
        }
        "decision" => engine::decision(store, p),
        "save_settings" => {
            store.save_settings(&p["settings"])?;
            Ok(json!({"ok":true}))
        }
        "tokens_status" => {
            let tokens = store.tokens()?;
            Ok(
                json!({"github":{"configured":!s(&tokens["github"]).is_empty()},"gitlab":{"configured":!s(&tokens["gitlab"]).is_empty()}}),
            )
        }
        "save_tokens" => {
            store.save_tokens(p)?;
            Ok(json!({"ok":true}))
        }
        "test_token" => {
            let site = s(&p["site"]);
            let stored = store.tokens()?;
            let token = p.get("token").map(s).unwrap_or(s(&stored[site]));
            if token.is_empty() {
                bail!("Enter a token first")
            }
            let client = reqwest::blocking::Client::builder()
                .user_agent("QuiverScout-Rust/0.2")
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(20))
                .build()?;
            let response = match site {
                "github" => client
                    .get("https://api.github.com/user")
                    .bearer_auth(token)
                    .send()?,
                "gitlab" => client
                    .get("https://gitlab.com/api/v4/user")
                    .header("PRIVATE-TOKEN", token)
                    .send()?,
                _ => bail!("Unknown token service"),
            };
            if !response.status().is_success() {
                bail!("Token rejected (HTTP {})", response.status().as_u16())
            }
            let remaining = response
                .headers()
                .get("x-ratelimit-remaining")
                .or_else(|| response.headers().get("ratelimit-remaining"))
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let user = Context::json_response(response)?;
            Ok(
                json!({"login":first(s(&user["login"]),s(&user["username"])),"message":format!("Authenticated: {}{}",first(s(&user["login"]),s(&user["username"])),if remaining.is_empty(){String::new()}else{format!(" · {remaining} requests remaining")})}),
            )
        }
        "export" => engine::export(store, p),
        "import" => store.import(std::path::Path::new(s(&p["path"]))),
        "open_url" => {
            let u = url::Url::parse(s(&p["url"]))?;
            if !matches!(u.scheme(), "http" | "https")
                || !u.username().is_empty()
                || u.password().is_some()
            {
                bail!("Only ordinary web URLs can be opened")
            }
            app.opener().open_url(u.as_str(), None::<&str>)?;
            Ok(json!({"ok":true}))
        }
        "open_data" => {
            app.opener()
                .open_path(store.dir.to_string_lossy().to_string(), None::<&str>)?;
            Ok(json!({"ok":true}))
        }
        "copy_text" => {
            app.clipboard().write_text(s(&p["text"]))?;
            Ok(json!({"ok":true}))
        }
        "twitter_account" => engine::twitter_account(store, p),
        "pick_file" => {
            let kind = s(&p["kind"]);
            let mut d = app.dialog().file();
            let path = match kind {
                "export_csv" | "export_json" | "decisions_path" | "taken_down_path" => {
                    let ext = if kind == "export_csv" { "csv" } else { "json" };
                    d = d.add_filter(ext, &[ext]);
                    let name = first(s(&p["name"]), s(&p["default_name"]));
                    if !name.is_empty() {
                        d = d.set_file_name(name)
                    }
                    d.blocking_save_file()
                }
                "quiver_csv" | "import" => {
                    if kind == "quiver_csv" {
                        d = d.add_filter("CSV", &["csv"])
                    } else {
                        d = d.add_filter("JSON", &["json"])
                    }
                    d.blocking_pick_file()
                }
                _ => bail!("Invalid file action"),
            };
            Ok(
                json!({"path":path.and_then(|p|p.into_path().ok()).map(|p|p.to_string_lossy().into_owned())}),
            )
        }
        "quit" => {
            app.exit(0);
            Ok(Value::Null)
        }
        _ => bail!("Unknown Scout action"),
    }
}
#[tauri::command]
async fn scout_call(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    let p = payload.unwrap_or(json!({}));
    let st = state.inner().clone();
    if action == "update_check" {
        let settings = st.store.settings().map_err(|e| e.to_string())?;
        return updater::check(
            &app,
            settings["skip_update_version"].as_str(),
            p["manual"] == true,
        )
        .await;
    }
    if action == "update_install" {
        let _guard = st.guard()?;
        updater::install(&app, s(&p["version"])).await?;
        return Ok(json!({"ok":true}));
    }
    let write = matches!(
        action.as_str(),
        "refresh"
            | "check_links"
            | "live_check"
            | "replacements"
            | "decision"
            | "save_settings"
            | "save_tokens"
            | "import"
            | "twitter_account"
    );
    let guard = if write { Some(st.guard()?) } else { None };
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        self::action(app, st, &action, &p).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run(dir: PathBuf) -> Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            match Store::open(dir) {
                Ok(store) => {
                    app.manage(AppState { store, busy: Arc::new(AtomicBool::new(false)) });
                }
                Err(error) => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    let handle = app.handle().clone();
                    app.dialog().message(format!("{error:#}"))
                        .title("Quiver Scout could not open its data")
                        .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![scout_call])
        .run(tauri::generate_context!())?;
    Ok(())
}
