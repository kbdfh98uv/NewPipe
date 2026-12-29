# SPDX-License-Identifier: GPL-3.0-or-later
# awk -v cycles=30 -f benchmarks/budget.awk window.csv
BEGIN { FS=","; if (!cycles) cycles=30 }
NR==1 { if ($4!="peak_kib") bad=1; next }
{
    step=(NR-2)
    expected=step==0?"search":(step%2?"active":"closed")
    if ($1!=int((step+1)/2) || $2!=expected || $3!~/^[0-9]+$/ || $4!~/^[0-9]+$/ || !$3 || !$4) bad=1
    if ($4>peak) peak=$4
    if ($3>peak) peak=$3
    if ($2=="active") active+=$3
}
END {
    if (bad || NR!=2+2*cycles) {print "Invalid or incomplete run";exit 2}
    printf "cycles=%d mean_active_mib=%.2f peak_mib=%.5f below_100_mib=%s\n",cycles,active/cycles/1024,peak/1024,peak<102400?"yes":"no"
    if (peak>=102400) exit 1
}
