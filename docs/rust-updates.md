# Rust release and Testing updates

The official Rust Stable build checks the public GitHub release metadata for
a strictly newer numbered `rust-v<version>` tag. It opens the release page for
manual downloads only and never installs unsigned executables. Old Python
`build-N` releases remain available for rollback, but their update mechanism
does not migrate to the Rust application. Branch previews remain isolated from
the old updater. No stable signing key or automatic installation feed has been
configured yet.

For a **future published Rust Testing channel**:

* Use a new Quiver Scout signing key pair, not another application's key.
  Set the Rust compiler environment variable
  `QUIVER_SCOUT_UPDATER_PUBKEY` to its public key in the format Tauri
  accepts. Keep the private signing key in CI's protected secrets and
  use Tauri's standard signed updater artifact generation.
* Set `QUIVER_SCOUT_CHANNEL=testing` only while building this channel's
  actual published packages. Never set it on ordinary branch previews.
* Set both the Cargo/Tauri application versions to the same strictly
  increasing numbered SemVer version (for example, `0.2.1`).
* The Rust release tag is `rust-v0.2.1` (replace the version as needed).
  Publish platform-appropriate Tauri updater artifacts and signatures
  under that tag. Use a current Tauri CLI that includes the application
  version in the authenticated signature comment; old signatures which
  authenticate bytes but not the version are intentionally rejected.
* The independent prerelease tag `rust-testing` carries `latest.json`
  with the newest Rust Testing version, release notes, publication date,
  and per-platform artifact URL/signature. Every asset URL must point at
  the exact versioned `rust-v<version>` tag in this repository over
  HTTPS. Publish a feed only after its referenced artifacts exist and
  have been verified to match their signatures.
* Do not replace `build-N`, the Python release, or its update feed.
  Do not mark the Rust Testing prerelease as the repository's newest
  stable release.

Use `tauri-plugin-updater` with `requireSignedVersion: true`; only the
Rust updater bridge is exposed, not the general updater plugin commands.
Tauri authenticates the complete artifact and its exact announced
application version before installation. The bridge also rejects
downgrades and rechecks the selected version just before downloading.

Installed NSIS/MSI, AppImage and macOS app bundles can use the signed
native updater. Unbundled executables, previews and distribution-owned
packages such as .deb use manual downloads; the preview never tries to
replace its executable or the old Python install. Automatic checks can
be disabled in Settings, and declining a particular version silences
future automatic prompts until a newer version is released. Manual
checks always work independently of that preference.

This document is a publishing contract, not a claim that a signed
release or corresponding channel feed already exists. Do not publish
either until the rewrite and update/restart behavior have passed native
packaged tests.
