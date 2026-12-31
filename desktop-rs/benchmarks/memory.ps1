# SPDX-License-Identifier: GPL-3.0-or-later
param([Parameter(Mandatory=$true)][int]$ProcessId,[ValidateRange(1,86400)][int]$Seconds=60)
$ErrorActionPreference='Stop'
$p=Get-Process -Id $ProcessId
$last=$p.TotalProcessorTime.TotalSeconds
$timer=[Diagnostics.Stopwatch]::StartNew()
$t=0
for($i=1;$i -le $Seconds;$i++){
    Start-Sleep -Seconds 1
    $p.Refresh()
    if($p.HasExited){ break }
    $now=$p.TotalProcessorTime.TotalSeconds
    $s=$timer.Elapsed.TotalSeconds
    $cpu=100*($now-$last)/($s-$t)
    $last=$now
    $t=$s
    $perf=Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$ProcessId" -ErrorAction SilentlyContinue
    $gpu=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name LIKE 'pid_$($ProcessId)_%'" -ErrorAction SilentlyContinue
    [pscustomobject]@{
        seconds=$s;
        cpu_pct_one_core=$cpu;
        rss_kib=$p.WorkingSet64/1024;
        peak_kib=$p.PeakWorkingSet64/1024;
        below_100_mib=($p.PeakWorkingSet64 -lt 100MB);
        private_commit_kib=$p.PrivateMemorySize64/1024;
        private_resident_kib=if($perf){$perf.WorkingSetPrivate/1024}else{0};
        shared_resident_kib=if($perf){($perf.WorkingSet-$perf.WorkingSetPrivate)/1024}else{0};
        dedicated_gpu_kib=if($gpu){($gpu|Measure-Object DedicatedUsage -Sum).Sum/1024}else{0};
        shared_gpu_kib=if($gpu){($gpu|Measure-Object SharedUsage -Sum).Sum/1024}else{0};
        threads=$p.Threads.Count
    }
}
