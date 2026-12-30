#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Usage: bash benchmarks/gallery.sh /path/to/np-ui >gallery.csv
# Each sample starts with its own empty profile, cache and X server.
set -euo pipefail
umask 077
export LC_ALL=C
src=$(dirname "$(realpath "$0")")
bin=$(realpath "${1:?Supply the path to a non-portable np-ui executable}")
if [[ ! -x "$bin" || -e "$(dirname "$bin")/portable" ]]; then
    echo "Usá un ejecutable np-ui sin marcador portable" >&2
    exit 2
fi
scratch=$(mktemp -d)
cd "$scratch"
echo "scratch=$PWD" >&2
rustc --edition 2024 "$src/server.rs"
ffmpeg -loglevel error -f lavfi -i testsrc2=size=1280x720 -frames:v 1 -threads 1 card.jpg
ulimit -c 0
shopt -s nullglob
args=(prlimit --data=$((640*1024*1024)))
if [[ -n "${CORES:-}" ]]; then args+=(taskset -c "$CORES"); fi

gallery() (
    cards=$1
    mkdir "$cards"
    cd "$cards"
    unset NP_INSTANCE
    export HOME="$PWD/home" XDG_CACHE_HOME="$PWD/cache" XDG_DATA_HOME="$PWD/data" XDG_CONFIG_HOME="$PWD/config"
    mkdir "$HOME"
    export NP_TEST_HEADLESS=1 NP_TIMING=1
    ln -s ../card.jpg card.jpg
    # The gallery never requests either media endpoint.
    : > clip.mp4
    : > silent.m4a
    NP_CARDS="$cards" ../server >server.log 2>&1 & server=$!
    Xvfb -displayfd 3 -screen 0 1024x600x24 -nolisten tcp 3>number >xlog 2>&1 & x=$!
    trap 'kill ${p:-} "$x" "$server" 2>/dev/null || true; wait || true' EXIT
    for attempt in {1..100}; do
        if [[ -s settings.json && -s number && -s expected.txt ]]; then break; fi
        sleep .1
    done
    [[ -s settings.json && -s number && -s expected.txt ]] || {
        echo "No se inició el servidor local o Xvfb ($PWD)" >&2
        exit 1
    }
    export DISPLAY=":$(cat number)"
    "${args[@]}" "$bin" >ui.log 2>&1 & p=$!
    window=$(timeout 20 xdotool search --sync --onlyvisible --limit 1 --name VoltTube)
    xdotool windowfocus "$window" windowsize "$window" 960 540
    sleep .5
    xdotool mousemove 773 180 click 1
    sleep 2
    xdotool mousemove 475 340

    # Move a fraction of a row per step. If a download was cancelled when
    # its card left the viewport, revisit the preceding rows on the way up.
    for step in {0..59}; do
        files=(thumbnails/*.npthumb)
        if (( ${#files[@]} == cards )); then break; fi
        if (( cards == 20 && ${#files[@]} > 0 )); then
            if (( step < 30 )); then button=5; else button=4; fi
            xdotool click --repeat 4 --delay 60 "$button"
        fi
        sleep .35
    done
    sleep 6
    files=(thumbnails/*.npthumb)
    if (( ${#files[@]} != cards )); then
        echo "Se cargaron ${#files[@]} de $cards miniaturas ($PWD)" >&2
        exit 1
    fi
    while IFS= read -r file; do
        cmp -s card.jpg "$file" || { echo "Miniatura ausente o incompleta en $PWD/$file" >&2; exit 1; }
    done <expected.txt

    # Rust's Debug representation for Duration uses ns, µs, ms or s.
    awk -v cards="$cards" -v files="${#files[@]}" '
        /^Primer cuadro UI listo / && !ms {
            if ($NF ~ /ms$/) ms=$NF+0
            else if ($NF ~ /ns$/) ms=$NF/1000000
            else if ($NF ~ /(µ|μ|u)s$/) ms=$NF/1000
            else if ($NF ~ /s$/) ms=$NF*1000
        }
        /^(VmRSS:|VmHWM:|Pss:|Private_Clean:|Private_Dirty:|Private_Hugetlb:|Threads:)/ {v[$1]=$2}
        END {
            if (!ms || !v["VmRSS:"] || !v["Pss:"] || !("Private_Dirty:" in v)) {
                print "No se pudo leer el primer cuadro o la memoria" > "/dev/stderr"
                exit 1
            }
            private=v["Private_Clean:"]+v["Private_Dirty:"]+v["Private_Hugetlb:"]
            OFS=","
            print cards,files,sprintf("%.3f",ms),v["VmRSS:"],v["Pss:"],private,v["Private_Dirty:"],v["VmHWM:"],v["Threads:"]
        }
    ' ui.log "/proc/$p/status" "/proc/$p/smaps_rollup"
)

echo 'cards,cached_files,first_frame_ms,rss_kib,pss_kib,private_kib,private_dirty_kib,peak_kib,threads'
gallery 1
gallery 20
