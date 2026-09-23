param(
    [Parameter(Mandatory)] [string] $Catalog,
    [string] $Image,
    [string] $FixtureRoot,
    [switch] $ObserveLeague
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$count = [int][bool]$Image + [int][bool]$FixtureRoot + [int][bool]$ObserveLeague
if ($count -ne 1) { throw 'Exactly one of -Image, -FixtureRoot or -ObserveLeague is required.' }
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$target = Join-Path $repo 'src-tauri\target\augment-probe'
$exe = Join-Path $target 'debug\companion-augment-probe.exe'
$previous = $env:CARGO_TARGET_DIR
try {
    $env:CARGO_TARGET_DIR = $target
    & cargo build --locked --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'Probe build failed. Use a Visual Studio Developer PowerShell with the MSVC linker.' }
    if ($Image) {
        & $exe --analyze-file $Catalog $Image
    } elseif ($FixtureRoot) {
        & node (Join-Path $PSScriptRoot 'check-fixtures.mjs') $FixtureRoot $Catalog $exe
    } else {
        & $exe --observe-league $Catalog
    }
    if ($LASTEXITCODE -ne 0) { throw 'Probe did not produce a valid observation. No fallback capture is attempted.' }
} finally {
    $env:CARGO_TARGET_DIR = $previous
}
