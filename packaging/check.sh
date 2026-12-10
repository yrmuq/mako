#!/bin/sh
set -eu
if [ "${1:-}" != --light ]; then
    cargo fmt --all --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
    if [ "${GITHUB_ACTIONS:-}" = true ]; then
        dbus-run-session -- cargo test --locked place::tests::placement_callback_runs_without_an_application_runtime -- --exact --ignored
    fi
fi
find packaging -name '*.sh' -print | while IFS= read -r script; do
    case "$(head -n 1 "$script")" in
        '#!/bin/bash') bash -n "$script" ;;
        *) sh -n "$script" ;;
    esac
done
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s packaging/ci -p 'test_*.py'
sh -n packaging/appimage/AppRun
