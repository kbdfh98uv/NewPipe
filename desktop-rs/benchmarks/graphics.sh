#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Per DRM client and region. Do not sum shared buffers across devices.
set -eu
pid=${1:?Usage: graphics.sh PID}
echo 'device,client,region,resident_kib'
awk '/^drm-pdev:/{dev=$2}
     /^drm-client-id:/{id=$2}
     /^drm-resident-/ && $3=="KiB" && id!="" {
        key=dev SUBSEP id SUBSEP $1
        if(!seen[key]++) print dev "," id "," $1 "," $2
     }
     FNR==1{dev="";id=""}' /proc/"$pid"/fdinfo/* 2>/dev/null || true
