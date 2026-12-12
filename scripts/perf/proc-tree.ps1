# CPU seconds, private and working-set bytes of a process and all of its
# descendants (the app, its WebView2 children, the overlay child), as JSON.
# Same tree rule as docs/MEASURING.md: only this run's PID chain counts.
# `role` is the Chromium process type (renderer, gpu-process, utility, ...)
# for WebView2 children, "main" for the root and "child" otherwise.
param([Parameter(Mandatory)][int]$Root)

$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine
$ids = @($Root); $frontier = @($Root)
while ($frontier.Count -gt 0) {
  $frontier = @($all | Where-Object { $frontier -contains $_.ParentProcessId } |
    ForEach-Object { $_.ProcessId } | Where-Object { $ids -notcontains $_ })
  $ids += $frontier
}
$rows = foreach ($id in $ids) {
  $p = Get-Process -Id $id -ErrorAction SilentlyContinue
  if ($p) {
    $line = ($all | Where-Object ProcessId -eq $id).CommandLine
    $role = if ($id -eq $Root) { "main" }
      elseif ($line -match "--type=([\w-]+)") { $Matches[1] }
      elseif ($p.ProcessName -eq "msedgewebview2") { "browser" }
      else { "child" }
    [pscustomobject]@{
      pid = $p.Id
      name = $p.ProcessName
      role = $role
      cpu = [double]$p.TotalProcessorTime.TotalSeconds
      priv = [int64]$p.PrivateMemorySize64
      ws = [int64]$p.WorkingSet64
    }
  }
}
@($rows) | ConvertTo-Json -Compress
