param([int]$Seconds=120)
$end=[DateTime]::UtcNow.AddSeconds($Seconds)
while([DateTime]::UtcNow -lt $end){
 $t=[DateTime]::UtcNow
 $cores=@(Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor | Select-Object Name,PercentProcessorTime)
 $io=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object Name -like 'lol-companion*' | Select-Object Name,IDProcess,PageFaultsPersec,IODataBytesPersec,IOWriteBytesPersec,IOReadBytesPersec)
 @{utc=$t.ToString('o');cores=$cores;io=$io} | ConvertTo-Json -Compress -Depth 4 | Add-Content (Join-Path $PSScriptRoot 'PerfProcs-cim.jsonl')
 $wait=2000-([DateTime]::UtcNow-$t).TotalMilliseconds;if($wait -gt 0){Start-Sleep -Milliseconds ([int]$wait)}
}
