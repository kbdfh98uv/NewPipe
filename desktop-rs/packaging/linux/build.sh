#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
if [[ ${NP_PGO:-0} == 1 ]]; then
    bash packaging/pgo.sh
    bin=target/release
else
    cargo build --locked --workspace --release --features mpv
    bin="${CARGO_TARGET_DIR:-target}/release"
fi
dest="${1:-target/package}"
install -Dm755 "$bin/np-ui" "$bin/np-cli" -t "$dest"
install -Dm644 extractors/youtube.js "$dest/extractors/youtube.js"
install -m644 LICENSE THIRD_PARTY.md README.md packaging/linux/newpipe.desktop packaging/linux/newpipe-rust.svg "$dest/"
install -Dm644 docs/*.md -t "$dest/docs"
if [[ ${NP_PORTABLE:-0} == 1 ]]; then touch "$dest/portable"; fi
