# WeiHuda_PC_Plugins

Public distribution channel for signed plugins used by the [WeiHuda_PC desktop client](https://github.com/CuminCom/WeiHuda_PC).

This repository is separate from the desktop application's update releases. The client reads the signed catalog from `releases/latest/download/plugin-catalog.json`; every package and catalog must verify against the public key pinned in the client. Packages are limited to HTTPS assets from this repository's GitHub Releases.

## Publishing rules

- Publish only reviewed source builds with an Ed25519 signed manifest and Wasm SHA-256.
- Sign the catalog, including package hashes, metadata, fixed download paths, and validity interval.
- Never upload private keys, DPAPI ciphertext, credentials, student data, request captures, or diagnostics.
- Do not ask third-party plugin authors to handle the maintainer signing key.
- Do not publish a package until the desktop client has verified catalog signature, package digest, manifest signature, and installation.

## Plugin source

The first plugin's Rust/Wasm source is in `evaluation/`. The desktop app repository contains the plugin center, sandbox runtime, typed host capabilities, package verification, and installation flow; this repository owns the plugin crate and its releases.

Build the Wasm module from this repository root with:

```powershell
cargo build --locked --release --manifest-path evaluation/Cargo.toml --target wasm32-unknown-unknown
```

The desktop app's `scripts/plugin-package.ps1` builds this crate when a maintainer explicitly packages the plugin. It defaults to the sibling checkout at `../WeiHuda_PC_Plugins/evaluation`, or accepts `-PluginSource` for another location.

The first installable plugin release, `v1.0.0`, is published with its signed package and catalog. Users install it through the WeiHuda_PC desktop app plugin center.
## Signed release assets

`catalog-entry.json` contains public display metadata for the evaluation plugin. The desktop app repository provides `scripts/build-plugin-release.ps1`; run it from that repository root:

```powershell
./scripts/build-plugin-release.ps1 -CatalogEntryTemplate ../WeiHuda_PC_Plugins/catalog-entry.json
```

The script writes a signed `.whpkg`, `plugin-catalog.json`, and an unsigned review copy under `release/plugin-release/v<plugin-version>/`. Upload only the `.whpkg` and signed `plugin-catalog.json` to the matching GitHub Release. Never upload the unsigned catalog or signing material.