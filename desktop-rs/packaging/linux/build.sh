#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked --workspace --release --features mpv
dest="${1:-target/package}"
install -Dm755 target/release/np-ui target/release/np-cli -t "$dest"
install -Dm644 extractors/youtube.js "$dest/extractors/youtube.js"
install -m644 LICENSE THIRD_PARTY.md README.md packaging/linux/newpipe.desktop packaging/linux/newpipe-rust.svg "$dest/"
if [[ ${NP_PORTABLE:-0} == 1 ]]; then touch "$dest/portable"; fi
