# QR encoding dependency

We use qrcodegen 1.8.0 (Project Nayuki, MIT) to encode QR modules in pure Rust.
Source: https://crates.io/crates/qrcodegen/1.8.0
Upstream: https://www.nayuki.io/page/qr-code-generator-library

We retain its source-header notice in LICENSE-qrcodegen.txt. The release
packager includes this file with every binary archive. No encoder source is
copied into our reader.
