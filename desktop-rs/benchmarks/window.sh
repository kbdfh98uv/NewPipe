#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# From desktop-rs. Run with a standalone np-ui and without a portable marker.
set -euo pipefail
cycles=${NP_CYCLES:-30}
[[ $cycles =~ ^[1-9][0-9]{0,3}$ ]] || exit 2
rest=${NP_REST_EVERY:-0}
[[ $rest =~ ^(0|[1-9][0-9]{0,3})$ ]] || exit 2
idle=${NP_IDLE_SECONDS:-0}
[[ $idle =~ ^(0|[1-9][0-9]{0,3})$ ]] || exit 2
src=$(dirname "$(realpath "$0")")
bin=$(realpath "${1:?Supply full path to a non-portable np-ui executable}")
if [[ -e "$(dirname "$bin")/portable" ]]; then
    echo "Usá un binario sin marcador portable para aislar la biblioteca" >&2
    exit 2
fi
cd "$(mktemp -d)"
echo "scratch=$PWD" >&2
rustc --edition 2024 "$src/server.rs"
ffmpeg -loglevel error -f lavfi -i testsrc2=size=640x360:rate=30 -t 2.5 -c:v libx264 -threads 2 -preset veryfast -an clip.mp4
ffmpeg -loglevel error -f lavfi -i anullsrc=r=48000:cl=stereo -t 2.5 -c:a aac silent.m4a
ffmpeg -loglevel error -f lavfi -i testsrc2=size=1280x720 -frames:v 1 -threads 1 card.jpg
./server & server=$!
Xvfb -displayfd 3 -screen 0 1024x600x24 -nolisten tcp 3>number >xlog 2>&1 & x=$!
trap 'kill ${p:-} "$server" "$x" 2>/dev/null || true; wait || true' EXIT
sleep 1
export DISPLAY=":$(cat number)" NP_TEST_HEADLESS=1 NP_TIMING=1 XDG_CACHE_HOME="$PWD/cache"
ulimit -c 0
args=(prlimit --data=$((640*1024*1024)))
if [[ -n "${CORES:-}" ]]; then args+=(taskset -c "$CORES");fi
"${args[@]}" "$bin" & p=$!
W=$(timeout 20 xdotool search --sync --onlyvisible --limit 1 --name VoltTube)
xdotool windowfocus "$W" windowsize "$W" 960 540
sleep .5
xdotool mousemove 773 180 click 1
sleep 2
for attempt in {1..50}; do
    if compgen -G 'thumbnails/*.npthumb' >/dev/null; then break; fi
    sleep .1
done
compgen -G 'thumbnails/*.npthumb' >/dev/null || { echo 'No se cargaron las miniaturas' >&2; exit 1; }
echo 'cycle,state,rss_kib,peak_kib,private_dirty_kib,threads,data_kib'
sample(){
  awk -v i="$1" -v step="$2" '/^(VmRSS|VmHWM|Private_Dirty|Threads|VmData):/{v[$1]=$2}END{OFS=",";print i,step,v["VmRSS:"],v["VmHWM:"],v["Private_Dirty:"],v["Threads:"],v["VmData:"]}' /proc/$p/status /proc/$p/smaps_rollup
}
sample 0 search
if ((idle)); then
    sleep 6
    bash "$src/memory.sh" "$p" "$idle" >idle.csv
fi
# The navigation and thumbnail workers retire on independent idle timers.
# Don't mistake a worker kept warm between two videos for an mpv thread.
# The CSV still reports all threads, including both types of worker.
non_worker_threads(){
    ps -T -p "$p" -o comm= | awk '$1!="volt-loader" && $1!="np-thumbnail"{n++} END{print n+0}'
}
idle_threads=$(non_worker_threads)
for i in $(seq 1 "$cycles"); do
    if (( i==1 ));then xdotool mousemove 222 188 click 1;else xdotool mousemove 433 230 click 1;fi
    sleep 1.5
    sample "$i" active
    import -window root -crop 260x130+310+135 frame.png
    colors=$(identify -format "%k" frame.png)
    echo "$i $colors" >>colors.txt
    if ((colors < 32)); then echo "Sin imagen en ciclo $i" >&2; exit 1; fi
    grep -q 'libmpv.so' /proc/$p/maps
    sleep 1.5
    for j in {1..20}; do
        if (( $(non_worker_threads) <= idle_threads ));then break;fi
        sleep .35
    done
    sleep .3
    sample "$i" closed
    awk -v i="$i" '/^[[:xdigit:]]+-/{region=$6; if(region=="") region="anonymous"} /^Private_Dirty:/{dirty[region]+=$2} END {for(k in dirty) if(dirty[k]>2048) print i,k,dirty[k]}' /proc/$p/smaps >>regions.txt
    if (( $(non_worker_threads) > idle_threads )); then echo "Hilos activos en ciclo $i" >&2;exit 1;fi
    if ((rest && i%rest==0)); then
        sleep 17
        sample "$i" rested >>rest.csv
        if grep -q 'libmpv.so' /proc/$p/maps; then
            echo "libmpv sigue mapeada tras el descanso del ciclo $i" >&2
            exit 1
        fi
    fi
done
