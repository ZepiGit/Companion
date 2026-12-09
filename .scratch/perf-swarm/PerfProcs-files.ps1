$end=[DateTime]::UtcNow.AddSeconds(150)
while([DateTime]::UtcNow -lt $end){
 $files=@();foreach($root in @((Join-Path $env:APPDATA 'dev.miche.lolcompanion'),(Join-Path $env:LOCALAPPDATA 'dev.miche.lolcompanion'))){$files+=@(Get-ChildItem $root -File -ErrorAction SilentlyContinue | Where-Object {$_.Name -match 'sqlite|rec_cache|mayhem_tiers|settings'} | Select-Object FullName,Length,@{n='modifiedUtc';e={$_.LastWriteTimeUtc.ToString('o')}})}
 @{utc=[DateTime]::UtcNow.ToString('o');files=$files}|ConvertTo-Json -Depth 4 -Compress|Add-Content (Join-Path $PSScriptRoot 'PerfProcs-files.jsonl')
 Start-Sleep -Seconds 2
}
