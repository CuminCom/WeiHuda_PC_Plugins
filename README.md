# WeiHuda_PC_Plugins

Public distribution channel for signed plugins used by the [WeiHuda_PC desktop client](https://github.com/CuminCom/WeiHuda_PC).

This repository is separate from the desktop application's update releases. The client reads the signed catalog from `releases/latest/download/plugin-catalog.json`; every package and catalog must verify against the public key pinned in the client. Packages are limited to HTTPS assets from this repository's GitHub Releases.

## Publishing rules

- Publish only reviewed source builds with an Ed25519 signed manifest and Wasm SHA-256.
- Sign the catalog, including package hashes, metadata, fixed download paths, and validity interval.
- Never upload private keys, DPAPI ciphertext, credentials, student data, request captures, or diagnostics.
- Do not ask third-party plugin authors to handle the maintainer signing key.
- Do not publish a package until the desktop client has verified catalog signature, package digest, manifest signature, and installation.

The repository has been created for the first plugin. No catalog or installable package is published yet.