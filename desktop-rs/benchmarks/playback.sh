#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Run from desktop-rs with a real DISPLAY or xvfb-run -a. Local, synthetic media only.
set -euo pipefail
: "${DISPLAY:?Use xvfb-run -a or an X11 session}"
cargo build --locked -p np-cli --features mpv --example stress
bin=$(realpath "${CARGO_TARGET_DIR:-target}/debug/examples/stress")
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
cd "$scratch"
export NP_TEST_HEADLESS=1
ffmpeg -loglevel error -f lavfi -i anullsrc=r=48000:cl=stereo -t 14 -c:a aac silent.m4a
cp silent.m4a alternate.m4a
for pair in nano:360 potato:480 normal:720 normal:1080; do
    h=${pair#*:}
    echo "profile=$pair"
    ffmpeg -loglevel error -f lavfi -i "testsrc2=size=$((h*16/9))x$h:rate=30" -t 14 \
        -c:v libx264 -threads 2 -preset veryfast -crf 24 -an "$h.mp4"
    NP_BENCH_PROFILE=${pair%:*} NP_HEIGHT=$h NP_CYCLES=1 NP_HOLD=10 \
        "$bin" "$PWD/$h.mp4" "$PWD/silent.m4a"
done
for mode in new reuse; do
    echo "mode=$mode"
    unset NP_STRESS_REUSE
    if [[ "$mode" == reuse ]]; then export NP_STRESS_REUSE=1; fi
    NP_BENCH_PROFILE=nano NP_HEIGHT=360 NP_HOLD=0 "$bin" "$PWD/360.mp4" "$PWD/silent.m4a" "$PWD/alternate.m4a"
done
