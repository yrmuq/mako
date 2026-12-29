#!/bin/sh
set -eu
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
dbus-run-session -- cargo test --locked --lib place::tests -- --ignored
node --check ui/place.js
cargo test --locked --workspace --features stable channel::
find packaging -type f ! -iname '*.env*' -name '*.sh' -exec sh -c '
    for script do sh -n "$script" || exit 1; done
' sh {} +
sh -n packaging/appimage/AppRun
cargo run --locked -- --help
