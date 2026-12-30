# Quiver Scout

**Find recompilations, decompilations and source ports that are missing from [Quiver Launcher](https://quiverlauncher.com).**

Quiver Scout is a desktop catalog maintainer for Windows and Linux. It compares the Quiver catalog against community project lists, matches repository aliases, and gives maintainers a single place to discover, triage and track projects. The application is written in Rust with a compact Tauri interface and a local SQLite cache.

![Quiver Scout showing the Missing catalog with sample data](docs/screenshot-rust.png)

*The new Rust/Tauri interface, showing a synthetic catalog for demonstration.*

## Download

[**Get the latest release**](https://github.com/CuddleBear92/Quiver-Scout/releases/latest)

| Platform | Package |
| --- | --- |
| Windows x64 (portable) | `QuiverScout-windows-x64-portable.zip` |
| Windows x64 (installer) | `QuiverScout-windows-x64-setup.exe` |
| Linux x64 (portable) | `QuiverScout-linux-x64.AppImage` |
| Linux x64 (Debian/Ubuntu) | `QuiverScout-linux-x64.deb` |
| Linux x64 (command line) | `QuiverScout-linux-x64-cli` |

For Windows portable, extract the **whole ZIP** to a writable directory, keep `portable.flag` beside the executable, and launch `Quiver Scout.exe`. Windows WebView2 is required. No Python runtime or installer is needed. The Windows ZIP also includes the command-line executable. On Linux, make the AppImage executable if necessary.

Release assets include `SHA256SUMS.txt` for integrity checking. The current Rust version checks for newer releases from within the application; manual downloads are required until signed automatic updates are configured. Older Python releases remain available in the release history.

### Moving from the old Python client

1. Close the original Quiver Scout.
2. Start the new Rust portable executable or installed application.
3. It imports the existing database, cached catalog, settings, tokens and lists on first launch, without overwriting your original data.

The SQLite layout is compatible; you do not need to rescan the entire catalog. Portable installations store data in `Quiver-Scout-data` beside the executable. Installed Rust applications use `%APPDATA%\\quiver-scout-rust` on Windows and the platform data directory on Linux. Existing Rust portable data is never replaced during an upgrade.

Shared decisions and taken-down lists are migrated as local copies to avoid changing your old shared files. Reconfigure their paths in Settings if you want to resume collaboration. Use **File → Open data folder** to find the active location. `QUIVER_SCOUT_HOME` or `--data-dir DIR` overrides it. Keep tokens and populated data folders private.

## Features

- **Discovery:** compare source catalogs with Quiver, find missing projects, and separate unsupported hosts. Match canonical repository URLs, alternate names and known creator/game metadata.
- **Triage:** Waiting, Blacklist and Linked lists let you record decisions, add notes and manually associate a project with a Quiver app.
- **Catalog monitoring:** inspect missing, moved, blocked or unreachable repositories; find potential replacement repositories and live-check Quiver's current listings.
- **Efficient refresh:** SQLite-backed conditional HTTP requests, ETag/Last-Modified caching, incremental sitemap and record processing, and first-seen dates. Full Refresh remains available for a fresh scan.
- **Flexible browsing:** search, source and platform filters, release and new-project filters, sorting, configurable columns, persistent per-tab layouts, keyboard shortcuts and a virtualized grid.
- **Source metadata:** published versions, dates, platforms, scores, stars, downloads and play counts when providers supply them.
- **Twitter/X:** follow announcement accounts through the public FxTwitter integration and inspect their project links.
- **Collaboration:** import/export JSON decisions and taken-down lists, merge by date, and export catalog results to CSV.
- **Local control:** dark/light/system themes, API token settings, manual update checks and a standalone CLI.

## Catalog sources

| Source | Scope |
| --- | --- |
| [Quiver Launcher](https://quiverlauncher.com) | Current catalog via API or CSV export |
| [RecompLauncher](https://recomplauncher.com) | PC catalog, releases, activity and player scores |
| [Decomp Buddy](https://tanookistudios.com/decomp-buddy/) | Published builds, releases and project metadata |
| [unbaked](https://unbaked.games) | Recent additions and optional fuller game scans |
| [PlayPorted](https://playported.com) | Port listings and project links from sitemaps |
| [OSGameClones](https://osgameclones.com) | Remakes, source releases and optional clones |
| [Cloned Games](https://clonedgames.com) | Project listings from public sitemap pages |
| [OSGL](https://trilarion.github.io/opensourcegames/) | Open-source remakes and clones |
| [FxTwitter](https://fxtwitter.com) | Public announcement-account project links |

Sources can be enabled individually. Clones are excluded unless enabled in Settings. Scout reuses unchanged catalogs and pages; a full refresh can take substantially longer for large sources. GitHub and GitLab tokens are optional, but help with repository lookup limits.

## Everyday workflow

1. **Refresh** the enabled sources (`F5`). Use **Full Refresh** (`Shift+F5`) only when you want to ignore cached results.
2. Open **Missing** to see projects not matched to Quiver on supported hosts. **Other sites** contains unsupported hosts. **In Quiver** shows the live catalog.
3. Filter by source, platform and release state. Double-click a project or press Enter to open its repository.
4. Use **Wait…**, **Blacklist…** or **Mark in Quiver…** to record a decision. Open **Taken down** or **Down in Quiver** to review link failures and potential replacement projects.
5. Use the **Twitter/X** view for announcements and **File → Export** or **Import** for sharing and automation.

No catalog edits are submitted to Quiver automatically. Decisions and cache data stay in the local application or the shared paths you explicitly configure.

## Command line

The standalone CLI uses the same database and settings as the desktop application:

```sh
quiver-scout-cli refresh
quiver-scout-cli refresh --full
quiver-scout-cli missing missing.csv --refresh
quiver-scout-cli missing waiting.csv --list waiting
quiver-scout-cli quiver-csv quiver-catalog.csv
quiver-scout-cli check-links --all
quiver-scout-cli export decisions decisions.json
quiver-scout-cli import decisions.json
```

Use `--data-dir DIR` for an explicit data folder. On Windows the binary is `quiver-scout-cli.exe`; the Linux release CLI can be renamed locally or invoked by its downloaded filename.

## Local data

| File | Purpose |
| --- | --- |
| `scout.db` | SQLite catalog, cached HTTP responses and pages, first-seen dates and link checks |
| `settings.json` | Sources, filtering, theme, sharing paths and column preferences |
| `decisions.json` | Waiting, Blacklist and Linked decisions |
| `taken-down.json` | Shared link-state and taken-down information |
| `tokens.json` | Optional private API tokens; never share this file |

Keep the database local. Share only the intended JSON lists with collaborators. A refresh rebuilds cached catalog data, while your decisions and settings are preserved.

## Development

Install Rust, Node.js and [Tauri's platform-specific prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
git clone https://github.com/CuddleBear92/Quiver-Scout
cd Quiver-Scout
npm exec --yes --package=@tauri-apps/cli@2.13.0 -- tauri dev
```

Build packages with `tauri build` using the same pinned CLI. Run the backend tests with:

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --no-default-features --tests
python -m unittest discover -s tests
```

The original Python source remains as a compatibility test oracle, not a production runtime. Native Rust tests, browser UI regression tests, Windows migration smoke tests and platform packaging are required by the [GitHub Actions workflow](.github/workflows/release.yml). Only main publishes numbered Rust releases. See [release notes](docs/releases/) and the [update policy](docs/rust-updates.md) for details.

## License

[MIT](LICENSE)
