$ErrorActionPreference='SilentlyContinue'
[System.Net.ServicePointManager]::ServerCertificateValidationCallback={$true}
$end=[DateTime]::UtcNow.AddMinutes(15)
while([DateTime]::UtcNow -lt $end){
 try {$w=New-Object Net.WebClient;$w.Proxy=$null;$s=$w.DownloadString('https://127.0.0.1:2999/liveclientdata/gamestats')|ConvertFrom-Json;$w.Dispose(); if($s.gameTime -gt 60){Write-Output "READY $([DateTime]::UtcNow.ToString('o')) gameTime=$($s.gameTime)";exit 0}}catch{}
 Start-Sleep -Seconds 10
}
Write-Output 'No gameTime > 60 observed before deadline';exit 1
