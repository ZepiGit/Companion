param([int]$Seconds=240,[string]$Label='PerfProcs', [switch]$CimFallback)
$ErrorActionPreference='Continue'
$out=Join-Path $PSScriptRoot "$Label-raw.jsonl"
$meta=Join-Path $PSScriptRoot "$Label-meta.json"
$start=[DateTime]::UtcNow
$inventory=Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine
$files=@()
$logDir=Join-Path $env:LOCALAPPDATA 'dev.miche.lolcompanion/logs'
$inventory | ConvertTo-Json -Depth 3 | Set-Content $meta
$prev=@{};$prevT=@{};$last=[DateTime]::UtcNow
$counterErrors=@()
while (([DateTime]::UtcNow-$start).TotalSeconds -lt $Seconds) {
  $loop=[DateTime]::UtcNow
  $ps=Get-Process -ErrorAction SilentlyContinue
  $dt=($loop-$last).TotalSeconds
  $rows=@();$tr=@()
  foreach($p in $ps) {
    try {
      $ms=$p.TotalProcessorTime.TotalMilliseconds
      if($prev.ContainsKey($p.Id)) {$rows+=@{pid=$p.Id;name=$p.ProcessName;cpu1c=100*($ms-$prev[$p.Id])/(1000*$dt);ws=$p.WorkingSet64;threads=$p.Threads.Count}}
      $prev[$p.Id]=$ms
      if($p.ProcessName -in @('lol-companion','msedgewebview2','League of Legends')) {
        foreach($t in $p.Threads) {
          try {$key="$($p.Id)/$($t.Id)";$tm=$t.TotalProcessorTime.TotalMilliseconds
            if($prevT.ContainsKey($key)) {$tr+=@{pid=$p.Id;tid=$t.Id;cpu1c=100*($tm-$prevT[$key])/(1000*$dt);state=[string]$t.ThreadState}}
            $prevT[$key]=$tm
          } catch {}
        }
      }
    } catch {}
  }
  $counter=Get-Counter -Counter @('\Processor(*)\% Processor Time','\Process(lol-companion*)\ID Process','\Process(lol-companion*)\Page Faults/sec','\Process(lol-companion*)\IO Data Bytes/sec','\Process(lol-companion*)\IO Write Bytes/sec','\GPU Engine(*)\Utilization Percentage') -ErrorAction SilentlyContinue -ErrorVariable ce
  if($ce){$counterErrors+=($ce | ForEach-Object {$_.ToString()})}
  $cs=@($counter.CounterSamples | Where-Object {$_.Path -notmatch 'gpu engine' -or $_.CookedValue -ge 0.1} | ForEach-Object {@{path=$_.Path;instance=$_.InstanceName;value=$_.CookedValue;status=$_.Status}})
  $watched=@(Get-ChildItem (Join-Path $env:LOCALAPPDATA 'dev.miche.lolcompanion') -File -Recurse -ErrorAction SilentlyContinue | Where-Object {$_.Name -match 'companion.*\.log$|sqlite|rec_cache\.json|mayhem_tiers\.json'} | Select-Object FullName,Length,@{n='modifiedUtc';e={$_.LastWriteTimeUtc.ToString('o')}})
  $cores=@();$io=@()
  if($CimFallback){
    $cores=@(Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor | Select-Object Name,PercentProcessorTime)
    $io=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object Name -like 'lol-companion*' | Select-Object Name,IDProcess,PageFaultsPersec,IODataBytesPersec,IOWriteBytesPersec,IOReadBytesPersec)
  }
  @{utc=$loop.ToString('o');dt=$dt;processes=$rows;threads=$tr;counters=$cs;files=$watched;cores=$cores;io=$io} | ConvertTo-Json -Depth 6 -Compress | Add-Content $out
  $last=$loop
  $remaining=2000-([DateTime]::UtcNow-$loop).TotalMilliseconds
  if($remaining -gt 0){Start-Sleep -Milliseconds ([int]$remaining)}
}
$counterErrors | Sort-Object -Unique | Set-Content (Join-Path $PSScriptRoot 'PerfProcs-counter-errors.txt')
Write-Output "Sampling complete: $out"
