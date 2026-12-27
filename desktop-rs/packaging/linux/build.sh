#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked --workspace --release --features mpv
dest="${1:-target/package}"
install -Dm755 target/release/np-ui target/release/np-cli -t "$dest"
install -Dm644 extractors/youtube.js "$dest/extractors/youtube.js"
