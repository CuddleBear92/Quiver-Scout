//! Rust/Tauri update channel. The old Python "build-N" releases are deliberately
//! not a source of executables for this app. Preview builds are test artifacts,
//! not releases. A future published Rust Testing build opts in at compile time,
//! with the public key of its *own* signing key pair (never a runtime/user key).
//! Artifact signing, signed version verification and package installation are
//! handled by Tauri's native updater, not a custom EXE swap.

#![cfg(any(feature = "desktop", test))]

use semver::Version;
use url::Url;

const REPO: &str = "CuddleBear92/Quiver-Scout";
const FEED: &str =
    "https://github.com/CuddleBear92/Quiver-Scout/releases/download/rust-testing/latest.json";
#[cfg(feature = "desktop")]
const PREVIEW_PAGE: &str = "https://github.com/CuddleBear92/Quiver-Scout/actions";

fn release_url(version: &Version) -> String {
    format!("https://github.com/{REPO}/releases/tag/rust-v{version}")
}

// Only production builds explicitly compiled for the dedicated Rust Testing
// channel may check/update themselves. A test artifact cannot drift into the
// Python stable release or into another feature branch.
fn configured(channel: Option<&str>, key: Option<&str>, debug: bool) -> bool {
    !debug && channel == Some("testing") && key.is_some_and(|key| !key.trim().is_empty())
}

fn selected_version(current: &Version, remote: &str) -> Result<Version, String> {
    let version = Version::parse(remote).map_err(|_| "Invalid update version.".to_owned())?;
    if &version <= current || !version.pre.is_empty() || !version.build.is_empty() {
        return Err("An update must be a newer numbered Rust Testing release.".into());
    }
    Ok(version)
}

// The first Rust stable release is a manual upgrade. Only exact numbered
// Rust tags are accepted when checking GitHub's public latest-release metadata.
fn stable_release_version(tag: &str) -> Option<Version> {
    let version = Version::parse(tag.strip_prefix("rust-v")?).ok()?;
    (version.pre.is_empty() && version.build.is_empty() && tag == format!("rust-v{version}"))
        .then_some(version)
}

// Notes and URLs in a feed are untrusted. Only install a versioned asset from
// the project's dedicated Rust release namespace. Tauri verifies that the
// signed payload itself is for this exact version, not just its URL.
fn validate_asset(version: &Version, url: &Url, signature: &str) -> Result<(), String> {
    let mut parts = url.path_segments().into_iter().flatten();
    let owner = parts.next();
    let repo = parts.next();
    let prefix = (parts.next(), parts.next());
    let tag = format!("rust-v{version}");
    let file_tag = parts.next();
    let filename = parts.next();
    let safe_filename = filename.is_some_and(|n| {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    });
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !owner.is_some_and(|o| o.eq_ignore_ascii_case("CuddleBear92"))
        || !repo.is_some_and(|r| r.eq_ignore_ascii_case("Quiver-Scout"))
        || prefix != (Some("releases"), Some("download"))
        || file_tag != Some(tag.as_str())
        || !safe_filename
        || parts.next().is_some()
        || signature.trim().is_empty()
    {
        return Err(
            "The update feed does not describe a signed, versioned Quiver Scout Rust asset.".into(),
        );
    }
    Ok(())
}

// Declining one update suppresses automatic prompts until a newer numbered
// release appears. A manual check still shows that version.
fn deferred(offered: &Version, skipped: Option<&str>, manual: bool) -> bool {
    !manual
        && skipped
            .and_then(|version| Version::parse(version).ok())
            .is_some_and(|version| offered <= &version)
}

#[cfg(feature = "desktop")]
mod desktop {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter};
    use tauri_plugin_updater::{Update, UpdaterExt};

    const CHANNEL: Option<&str> = option_env!("QUIVER_SCOUT_CHANNEL");
    const PUBLIC_KEY: Option<&str> = option_env!("QUIVER_SCOUT_UPDATER_PUBKEY");

    static INSTALLING: AtomicBool = AtomicBool::new(false);

    fn can_update() -> bool {
        configured(CHANNEL, PUBLIC_KEY, cfg!(debug_assertions))
    }

    fn installer() -> bool {
        use tauri::utils::{config::BundleType, platform::bundle_type};
        if std::env::current_exe().ok().and_then(|exe| exe.parent().map(|p| p.join("portable.flag")))
            .is_some_and(|flag| flag.is_file()) {
            return false;
        }
        matches!(
            bundle_type(),
            Some(BundleType::Nsis | BundleType::Msi | BundleType::AppImage | BundleType::App)
        )
    }

    fn response(app: &AppHandle, status: &str, message: &str) -> Value {
        json!({
            "currentVersion": app.package_info().version.to_string(),
            "channel": match CHANNEL { Some("stable") => "stable", Some("testing") => "testing", _ => "preview" },
            "available": false,
            "version": null,
            "notes": null,
            "date": null,
            "kind": if can_update() && installer() { "installer" } else { "manual" },
            "releaseUrl": if CHANNEL == Some("stable") { "https://github.com/CuddleBear92/Quiver-Scout/releases/latest" } else { PREVIEW_PAGE },
            "status": status,
            "message": message,
        })
    }

    async fn fetch(app: &AppHandle) -> Result<Option<Update>, String> {
        if !can_update() {
            return Err("This is a branch-only preview or unsigned build; install another Rust test artifact manually.".into());
        }
        let endpoint = Url::parse(FEED).map_err(|e| e.to_string())?;
        let updater = app
            .updater_builder()
            .pubkey(PUBLIC_KEY.unwrap_or_default())
            .endpoints(vec![endpoint])
            .and_then(|builder| builder.header("Cache-Control", "no-cache"))
            .and_then(|builder| builder.header("Pragma", "no-cache"))
            .map_err(|e| e.to_string())?
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(|e| e.to_string())?;
        let Some(offer) = updater.check().await.map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let version = selected_version(&app.package_info().version, &offer.version)?;
        validate_asset(&version, &offer.download_url, &offer.signature)?;
        // restore_update enforces require_signed_version independently of
        // the plugin config. Only the signed bytes for the exact advertised
        // version may be installed, even if a feed entry is malformed.
        updater
            .restore_update(offer.raw_json)
            .map_err(|e| e.to_string())
    }

    async fn check_stable(app: &AppHandle, skipped: Option<&str>, manual: bool) -> Result<Value, String> {
        // Metadata only. No unsigned artifact is downloaded or executed.
        let client = reqwest::Client::builder()
            .user_agent("QuiverScout-Rust")
            .timeout(Duration::from_secs(15))
            .build().map_err(|e| e.to_string())?;
        let release = async {
            client.get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
                .send().await?.error_for_status()?.json::<Value>().await
        }.await;
        let Ok(release) = release else {
            return Ok(response(app, "feedUnavailable", "Could not check GitHub releases. Try again later."));
        };
        let Some(version) = release["tag_name"].as_str().and_then(stable_release_version) else {
            return Ok(response(app, "feedUnavailable", "No public Rust release is available yet."));
        };
        if release["draft"] == true || release["prerelease"] == true {
            return Ok(response(app, "feedUnavailable", "No public Rust stable release is available yet."));
        }
        if version <= app.package_info().version {
            return Ok(response(app, "upToDate", "You're on the newest Quiver Scout release."));
        }
        let skipped = deferred(&version, skipped, manual);
        let mut result = response(app, if skipped {"skipped"} else {"available"},
            "A new Quiver Scout version is available. Download it from the release page; this build requires a manual update.");
        result["available"] = json!(!skipped);
        result["version"] = json!(version.to_string());
        result["notes"] = release["body"].clone();
        result["date"] = release["published_at"].clone();
        result["releaseUrl"] = json!(release_url(&version));
        Ok(result)
    }

    /// Manual checks may re-offer a declined version. The caller saves
    /// skip_update_version/check_updates in the ordinary settings file.
    pub async fn check(
        app: &AppHandle,
        skipped: Option<&str>,
        manual: bool,
    ) -> Result<Value, String> {
        if CHANNEL == Some("stable") && !cfg!(debug_assertions) {
            return check_stable(app, skipped, manual).await;
        }
        if CHANNEL != Some("testing") || cfg!(debug_assertions) {
            return Ok(response(app, "preview", "This is a branch-only test build. Get newer Rust previews from GitHub Actions; it will not install the old Python releases."));
        }
        if !can_update() {
            return Ok(response(app, "notConfigured", "This Testing build does not have a trusted update key. Install a newer signed Rust build manually."));
        }
        let update = match fetch(app).await {
            Ok(Some(update)) => update,
            Ok(None) => return Ok(response(app, "upToDate", "You're on the newest Rust Testing build.")),
            Err(_) => return Ok(response(app, "feedUnavailable", "No verified Rust Testing update could be checked. The feed may not be published yet or GitHub may be unavailable. Try again or check test artifacts manually.")),
        };
        let version = selected_version(&app.package_info().version, &update.version)?;
        let is_deferred = deferred(&version, skipped, manual);
        let mut result = response(
            app,
            if is_deferred { "skipped" } else { "available" },
            if is_deferred {
                "You declined this version; automatic prompts resume with a newer release."
            } else if installer() {
                "A new Rust Testing release is available."
            } else {
                "A new Rust Testing release is available; this package must be updated manually."
            },
        );
        result["available"] = json!(!is_deferred);
        result["version"] = json!(update.version);
        result["notes"] = json!(update.body);
        result["date"] = json!(update.date.map(|date| date.to_string()));
        result["releaseUrl"] = json!(release_url(&version));
        Ok(result)
    }

    struct InstallGuard;
    impl Drop for InstallGuard {
        fn drop(&mut self) {
            INSTALLING.store(false, Ordering::Release);
        }
    }

    fn phase(app: &AppHandle, phase: &str) {
        let _ = app.emit("update-state", json!({"phase": phase}));
    }

    /// The caller must also exclude active refresh/link-check/settings writes
    /// before invoking this. This guard prevents a second concurrent update.
    pub async fn install(app: &AppHandle, selected: &str) -> Result<(), String> {
        if !can_update() || !installer() {
            return Err(
                "This build cannot self-update. Download a newer Rust Testing package manually."
                    .into(),
            );
        }
        let version = selected_version(&app.package_info().version, selected)?;
        if INSTALLING.swap(true, Ordering::AcqRel) {
            return Err("An update is already in progress.".into());
        }
        let _guard = InstallGuard;
        let result = async {
            let update = fetch(app)
                .await?
                .ok_or_else(|| "No newer Rust Testing release is available.".to_owned())?;
            if update.version != version.to_string() {
                return Err(
                    "The offered release changed; check updates again before installing.".into(),
                );
            }
            phase(app, "downloading");
            let mut downloaded = 0u64;
            let mut last_report = Instant::now() - Duration::from_secs(1);
            let bytes = update
                .download(
                    |chunk, total| {
                        downloaded += chunk as u64;
                        if last_report.elapsed() >= Duration::from_millis(100) {
                            let _ = app.emit(
                                "update-progress",
                                json!({"downloaded": downloaded, "total": total}),
                            );
                            last_report = Instant::now();
                        }
                    },
                    || {},
                )
                .await
                .map_err(|e| format!("Update download or signature verification failed: {e}"))?;
            let _ = app.emit(
                "update-progress",
                json!({"downloaded": bytes.len(), "total": bytes.len()}),
            );
            phase(app, "installing");
            // Native installation verifies the bytes again. Windows exits
            // after successfully launching the installer, which itself
            // restarts; other platforms explicitly relaunch here.
            update
                .install(bytes)
                .map_err(|e| format!("Update installation failed: {e}"))?;
            app.restart();
            #[allow(unreachable_code)]
            Ok(())
        }
        .await;
        phase(app, "idle");
        result
    }
}

#[cfg(feature = "desktop")]
pub use desktop::{check, install};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_metadata_accepts_only_numbered_rust_releases() {
        assert_eq!(stable_release_version("rust-v0.2.2"), Some(Version::new(0, 2, 2)));
        for tag in ["build-123", "v0.2.2", "rust-testing", "rust-v0.2.2-rc.1", "rust-v0.2.2+build", "rust-v02.2.2"] {
            assert!(stable_release_version(tag).is_none(), "{tag}");
        }
    }

    #[test]
    fn only_explicit_signed_rust_testing_can_update() {
        assert!(configured(Some("testing"), Some("public"), false));
        for channel in [
            None,
            Some("rust-rewrite"),
            Some("main"),
            Some("feature/testing"),
            Some("preview"),
        ] {
            assert!(!configured(channel, Some("public"), false));
        }
        assert!(!configured(Some("testing"), None, false));
        assert!(!configured(Some("testing"), Some("  "), false));
        assert!(!configured(Some("testing"), Some("public"), true));
    }

    #[test]
    fn feed_namespace_and_version_are_pinned() {
        let version = Version::parse("0.2.604").unwrap();
        assert!(!FEED.ends_with("releases/latest/download/latest.json"));
        assert_eq!(
            release_url(&version),
            "https://github.com/CuddleBear92/Quiver-Scout/releases/tag/rust-v0.2.604"
        );
        let valid = "https://github.com/CuddleBear92/Quiver-Scout/releases/download/rust-v0.2.604/Quiver_Scout_0.2.604_x64-setup.exe";
        assert!(validate_asset(&version, &Url::parse(valid).unwrap(), "not-empty").is_ok());
        assert!(validate_asset(&version, &Url::parse(valid).unwrap(), "").is_err());
        for invalid in [
            valid.replace("https:", "http:"),
            valid.replace("github.com/", "another.example/"),
            valid.replace("CuddleBear92/", "other-owner/"),
            valid.replace("Quiver-Scout/", "other-project/"),
            valid.replace("rust-v0.2.604/", "build-604/"),
            valid.replace("rust-v0.2.604/", "rust-v0.2.603/"),
            format!("{valid}?asset=changed"),
            format!("{valid}#fragment"),
            format!("{valid}/extra"),
        ] {
            assert!(
                validate_asset(&version, &Url::parse(&invalid).unwrap(), "not-empty").is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn newer_numbered_versions_only_and_decline_until_newer() {
        let current = Version::parse("0.2.604").unwrap();
        assert!(selected_version(&current, "0.2.605").is_ok());
        for invalid in [
            "0.2.603",
            "0.2.604",
            "0.2.605-beta",
            "0.2.605+build",
            "build-605",
        ] {
            assert!(selected_version(&current, invalid).is_err());
        }
        let offered = selected_version(&current, "0.2.605").unwrap();
        assert!(deferred(&offered, Some("0.2.605"), false));
        assert!(deferred(&offered, Some("0.2.606"), false));
        assert!(!deferred(&offered, Some("0.2.605"), true));
        assert!(!deferred(&offered, Some("0.2.604"), false));
        assert!(!deferred(&offered, Some("invalid"), false));
        assert!(!deferred(&offered, None, false));
    }
}
