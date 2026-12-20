#!/bin/sh
set -eu
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
dbus-run-session -- cargo test --locked --lib place::tests -- --ignored
node --check ui/place.js
node --check packaging/tests/gear-lever.mjs
find packaging -name '*.sh' -exec sh -n {} \;
sh -n packaging/appimage/AppRun
cargo run --locked -- --help
