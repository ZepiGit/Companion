param(
  [ValidateRange(1, 65535)]
  [int]$Port = 5173,
  [switch]$HostAll
)

$repoRoot = Split-Path -Parent $PSScriptRoot
$previousPort = $env:VITE_PORT
$previousHost = $env:VITE_HOST
Push-Location $repoRoot
try {
  $env:VITE_PORT = [string]$Port
  if ($HostAll) { $env:VITE_HOST = "0.0.0.0" }
  Write-Host "LoLCompanion DEV PREVIEW: http://127.0.0.1:$Port/dev-preview.html"
  & npm.cmd run dev
  exit $LASTEXITCODE
} finally {
  $env:VITE_PORT = $previousPort
  $env:VITE_HOST = $previousHost
  Pop-Location
}
