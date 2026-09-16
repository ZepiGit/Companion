param(
  [ValidateSet(5173)]
  [int]$Port = 5173
)

$repoRoot = Split-Path -Parent $PSScriptRoot
$previousPort = $env:VITE_PORT
Push-Location $repoRoot
try {
  $env:VITE_PORT = [string]$Port
  Write-Host "Starting the integration-only Tauri runtime on Vite port $Port."
  & npm.cmd run tauri:dev
  exit $LASTEXITCODE
} finally {
  $env:VITE_PORT = $previousPort
  Pop-Location
}
