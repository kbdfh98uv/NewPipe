#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Sample one running Linux process without changing its allocator or caches.
set -eu
pid=${1:?Usage: memory.sh PID [seconds]}
seconds=${2:-60}
hz=$(getconf CLK_TCK)
stat=/proc/$pid/stat
ticks(){ awk '{print $14+$15}' "$stat"; }
last=$(ticks)
echo second,rss_kib,peak_kib,threads,pss_kib,private_dirty_kib,available_kib,swapin_pages_total,swapout_pages_total,cpu_pct_one_core
for ((n=1;n<=seconds;n++)); do
    sleep 1
    now=$(ticks)
    awk -v n="$n" -v ticks="$((now-last))" -v hz="$hz" '
    /^(VmRSS:|VmHWM:|Threads:|Pss:|Private_Dirty:|MemAvailable:|pswpin |pswpout )/{a[$1]=$2}
    END{OFS=",";print n,a["VmRSS:"],a["VmHWM:"],a["Threads:"],a["Pss:"],a["Private_Dirty:"],a["MemAvailable:"],a["pswpin"],a["pswpout"],100*ticks/hz}
    ' "/proc/$pid/status" "/proc/$pid/smaps_rollup" /proc/meminfo /proc/vmstat
    last=$now
done
