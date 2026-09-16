param(
  [ValidateRange(1, 65535)]
  [int]$Port = 5173,
  [switch]$Headed
)

$repoRoot = Split-Path -Parent $PSScriptRoot
$previousPort = $env:VITE_PORT
$previousBaseUrl = $env:PLAYWRIGHT_BASE_URL
Push-Location $repoRoot
try {
  $env:VITE_PORT = [string]$Port
  $env:PLAYWRIGHT_BASE_URL = "http://127.0.0.1:$Port"
  $script = if ($Headed) { "test:ui:headed" } else { "test:ui" }
  & npm.cmd run $script
  exit $LASTEXITCODE
} finally {
  $env:VITE_PORT = $previousPort
  $env:PLAYWRIGHT_BASE_URL = $previousBaseUrl
  Pop-Location
}
