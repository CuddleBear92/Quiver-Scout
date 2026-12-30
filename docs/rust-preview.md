# Quiver Scout Rust/Tauri preview

This is an isolated candidate, not a replacement for the existing Python release.
The Rust process owns all catalog, link-check, comparison, settings and database work.
The interface uses the native WebView and a dependency-free, virtualised grid.
The existing Python implementation and tests remain on this branch as the parity oracle;
they are not bundled in the Rust executable.

## Build and run

Install Rust/Tauri's native prerequisites. From the repository root:
```sh
npm exec --yes --package=@tauri-apps/cli@2.13.0 -- tauri build
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --locked --tests
```
The test and release workflow uploads a standalone Windows portable ZIP, Windows NSIS and Linux desktop packages
and the standalone command-line executable, without publishing releases from branches or changing
legacy release assets. The built-in updater is channel-isolated and intentionally
manual for unsigned preview artifacts (see [rust-updates.md](rust-updates.md)).

## Data and testing

Installed previews use `quiver-scout-testing` under your platform's user-data directory.
The Windows portable artifact includes `portable.flag`, which places Scout's data
in `Quiver-Scout-data` beside the executable. On first launch with no existing
portable data, it copies the original `%APPDATA%\quiver-scout` database using a
verified SQLite backup, settings, tokens, decisions and taken-down lists. If the
legacy folder is absent, it tries the Preview 1 data folder. Custom shared lists
are copied locally to keep the original lists untouched. Close the old app before
launching the portable preview. The portable directory must be writable; never share
the populated data folder. Existing portable data is not overwritten.
See [portable-preview.txt](portable-preview.txt).
The new application uses the existing SQLite layout, compressed cache format, decisions,
taken-down lists, and settings schema. Test with disposable data or import copies of the
shared JSON files. A supplied `QUIVER_SCOUT_HOME` or `--data-dir` opens that specific
directory; do not run two applications against the same writable directory concurrently.
The legacy app, main branch, stable releases, and live shared files are not changed by default.

The fixture parity tests compare actual parsed fields from all external source formats against
outputs of the original Python code, exercise cache validators, matching, decisions, old
JSON migration and link-state classification. Native packaged and real source behavior
must additionally be tested; performance improvements should not be inferred from language alone.
