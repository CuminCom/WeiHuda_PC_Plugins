# WeiHuda_PC_Plugins

This repository contains the plugin runtime source distributed through the [WeiHuda_PC desktop client](https://github.com/CuminCom/WeiHuda_PC). The current formal plugin release is **v1.0.3**. Release 1.0.3 adds the generic title visibility declaration so the host can hide the plugin-provided duplicate page title. Its source is maintained here; the desktop application's plugin center, sandbox runtime, typed host capabilities, package verification, and installation flow are maintained in the main client repository.

The evaluation plugin v1.0.3 is available from the plugin center in the Windows app. Users can install it there and manually check the plugin catalog for updates. Plugin releases are separate from desktop application releases.

## Source and version

The plugin crate is `evaluation/`. Build its Wasm module from this repository root with:

```powershell
cargo build --locked --release --manifest-path evaluation/Cargo.toml --target wasm32-unknown-unknown
```

The plugin source version is declared by `evaluation/Cargo.toml` and resolved by this plugin repository's `Cargo.lock`. The main client's `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock` describe the desktop application package, not this plugin's version. When changing the plugin version, also update the embedded manifest version in the main client's `src-tauri/src/bin/plugin_sign.rs` and review the versioned package filename and preview/archive include paths in `scripts/plugin-package.ps1`, `scripts/build-evaluation-stage-preview.ps1`, `scripts/source-archive.ps1`, and `src-tauri/src/plugin_store.rs`. The catalog display metadata is in `catalog-entry.json`.

## Build and sign a release

The main client repository owns `scripts/build-plugin-release.ps1`, the package builder, and the plugin signing tool. Run the release builder from the main client repository root. It reads this repository's `evaluation/` source and `catalog-entry.json`, builds the Wasm package, signs it, creates the catalog, verifies its signature, and prints SHA-256 hashes. The signer uses the maintainer's local DPAPI-protected signing key; the key and protected key material must remain on the maintainer's machine.

```powershell
./scripts/build-plugin-release.ps1 -CatalogEntryTemplate ../WeiHuda_PC_Plugins/catalog-entry.json
```

By default, output is written under `release/plugin-release/v<plugin-version>/` in the main client repository. The directory contains the versioned `.whpkg`, the signed `plugin-catalog.json`, and `catalog-unsigned.json` for local review. Review the generated package and signed catalog and verify the hashes before publication.

## GitHub Release uploads

For the matching plugin GitHub Release, upload **only** the `.whpkg` and signed `plugin-catalog.json`. Never upload `catalog-unsigned.json`, private or DPAPI-protected signing material, credentials, student data, request captures, or diagnostics. Do not ask plugin authors to handle the maintainer signing key.

The client verifies the catalog signature, package digest, and signed package manifest before installation. A release is ready to publish only after the source and generated assets have been reviewed and the client installation flow has been checked. Creating a GitHub Release or uploading assets requires the user's explicit authorization for that release.
