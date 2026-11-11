param(
    [Parameter(Mandatory)] [string] $Catalog,
    [ValidateSet('arena', 'mayhem')] [string] $Mode,
    [string] $Image,
    [string] $FixtureRoot,
    [string] $Fixtures,
    [switch] $ObserveLeague
)
# Diagnostic that runs the same recognition code as the augment overlay
# (src-tauri/examples/augment_probe.rs). It sends no input and uploads nothing.
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$count = [int][bool]$Image + [int][bool]$FixtureRoot + [int][bool]$ObserveLeague
if ($count -ne 1) { throw 'Exactly one of -Image, -FixtureRoot or -ObserveLeague is required.' }
if (-not $FixtureRoot -and -not $Mode) { throw '-Mode arena|mayhem is required for -Image and -ObserveLeague.' }
$manifest = Join-Path $repo 'src-tauri\Cargo.toml'
# The cargo workspace builds into <repo>\target (root), not src-tauri\target.
$exe = Join-Path $repo 'target\debug\examples\augment_probe.exe'
& cargo build --locked --manifest-path $manifest --example augment_probe
if ($LASTEXITCODE -ne 0) { throw 'Probe build failed. Use a Visual Studio Developer PowerShell with the MSVC linker.' }
if ($Image) {
    & $exe --analyze-file $Catalog $Image --mode $Mode
} elseif ($FixtureRoot) {
    $list = if ($Fixtures) { $Fixtures } else { Join-Path $PSScriptRoot 'fixtures.json' }
    & node (Join-Path $PSScriptRoot 'check-fixtures.mjs') $FixtureRoot $Catalog $exe $list
} else {
    & $exe --observe-league $Catalog --mode $Mode
}
if ($LASTEXITCODE -ne 0) { throw 'Probe did not produce a valid observation. No fallback capture is attempted.' }
