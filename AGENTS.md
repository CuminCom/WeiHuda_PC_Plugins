# Repository instructions

## Repository role and state

This repository owns the source code for plugins distributed by the WeiHuda_PC Windows client. Plugin runtime source is in `evaluation/`; the main client repository owns the plugin center, sandbox runtime, typed host capabilities, package verification and installation, as well as the package/release scripts and signing tool. The current formal plugin release is v1.0.1; check the files and Git state before treating that as current for a later task.

At the start of maintenance work, from this repository root:

```powershell
git status -sb
git log -1 --oneline
git tag --list 'v*' --sort=-version:refname
Get-Content -LiteralPath evaluation/Cargo.toml -Encoding UTF8
Get-Content -LiteralPath RELEASE-v1.0.1.md -Encoding UTF8
```

Use the actual latest release notes filename if it has changed. Review existing working tree edits and relevant history before editing; preserve user changes. Confirm the repository's current release state from source, release notes, and Git metadata rather than relying on an old README statement.

## Keep plugin versions synchronized

The plugin source version is declared in `evaluation/Cargo.toml` and resolved in this plugin repository's `Cargo.lock`. The main client's `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock` are for the desktop application package; they do not declare the plugin source version. When changing the plugin version, synchronize the embedded manifest version in the main client's `src-tauri/src/bin/plugin_sign.rs`. Also inspect and update any versioned package filename or preview/archive include path in the main client's `scripts/plugin-package.ps1`, `scripts/build-evaluation-stage-preview.ps1`, `scripts/source-archive.ps1`, and `src-tauri/src/plugin_store.rs`. Check each location against the intended release version; do not hand-edit this plugin repo's generated lockfile without updating it through Cargo.

The main client repository owns `scripts/build-plugin-release.ps1`, `scripts/plugin-package.ps1`, `src-tauri/src/bin/plugin_sign.rs`, and the key handling used by the signer. Read those files before preparing a release. The maintainer signing key is protected with local Windows DPAPI and must never leave the maintainer's machine. Do not copy, export, print, commit, or upload private key material or DPAPI-protected key data.

## After source changes

Review the source diff and inspect the plugin manifest, permissions, and runtime behavior affected by the change. Keep plugin capability requests within the typed capabilities exposed by the main client; do not add general network, cookie, or arbitrary request access. Confirm the plugin package is built from this repository's reviewed source and that any version change is reflected in the plugin manifest and lockfile, the signer's embedded manifest version, and the main client's versioned package or preview paths.

Before release, inspect the main client's current release instructions and builder, then review the generated package, signed catalog, package digest, catalog signature, metadata, and download URL. The main-client builder writes release outputs under `release/plugin-release/v<plugin-version>/` by default. It generates a `.whpkg`, signed `plugin-catalog.json`, and local `catalog-unsigned.json` review copy.

## Publication and authorization

Plugin GitHub Releases are separate from desktop client Releases. Do not create a plugin Release, upload assets, or publish a new version unless the user has explicitly authorized that publication. For an authorized release, use the main client's `scripts/build-plugin-release.ps1`; do not invent a separate signing path. Upload only the `.whpkg` and signed `plugin-catalog.json` to the matching plugin Release.

Never upload or commit `catalog-unsigned.json`, private keys, DPAPI-protected signing material, credentials, student data, personal request captures, or diagnostics. In particular, an unsigned catalog is a local review artifact and is never a release asset. Keep source archives and release assets free of student and account data.

## Scope and delivery

Keep changes within the files the user requested. Do not commit or push unless asked. Report which files changed, the checks performed, and any release action that remains. Do not claim a live school service or client installation was verified from source-only review.
