param([int]$Seconds = 20)
# Read-only: samples CPU (% of one core) and GPU engine utilisation per process
# for Companion, its overlay child, WebView2 helpers, League and DWM.
$names = @("lol-companion", "msedgewebview2", "League of Legends", "dwm")
$procs = Get-Process -Name $names -ErrorAction SilentlyContinue
$pids = @{}; foreach ($p in $procs) { $pids[$p.Id] = $p.ProcessName }
$cpu0 = @{}; foreach ($p in $procs) { $cpu0[$p.Id] = $p.TotalProcessorTime.TotalMilliseconds }
$t0 = Get-Date
$gpuSamples = @{}
$n = [Math]::Max(1, [int]($Seconds / 2))
for ($i = 0; $i -lt $n; $i++) {
  $c = Get-Counter '\GPU Engine(*)\Utilization Percentage' -ErrorAction SilentlyContinue
  foreach ($s in $c.CounterSamples) {
    if ($s.InstanceName -match 'pid_(\d+)_.*engtype_(\w+)') {
      $id = [int]$Matches[1]; $eng = $Matches[2]
      if ($pids.ContainsKey($id)) { $k = "$id/$eng"; $gpuSamples[$k] = ($gpuSamples[$k] + $s.CookedValue) }
    }
  }
}
$elapsed = ((Get-Date) - $t0).TotalMilliseconds
"{0,-18} {1,6} {2,8} {3,8} {4,9}" -f "process", "pid", "cpu%1c", "ws MB", "threads"
foreach ($p in (Get-Process -Id ([int[]]@($pids.Keys)) -ErrorAction SilentlyContinue)) {
  $d = $p.TotalProcessorTime.TotalMilliseconds - $cpu0[$p.Id]
  "{0,-18} {1,6} {2,8:N1} {3,8:N0} {4,9}" -f $p.ProcessName, $p.Id, (100 * $d / $elapsed), ($p.WorkingSet64 / 1MB), $p.Threads.Count
}
"--- GPU engine avg % (over $n samples)"
foreach ($k in ($gpuSamples.Keys | Sort-Object)) {
  $id = [int]($k.Split('/')[0]); $v = $gpuSamples[$k] / $n
  if ($v -ge 0.1) { "{0,-18} {1,-12} {2,6:N1}" -f $pids[$id], $k, $v }
}
