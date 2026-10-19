$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root 'build'
$deps = Join-Path $root '.deps'
if (-not (Test-Path -LiteralPath "$deps/json.hpp")) { throw 'Run the full native build once before this isolated harness build' }
$dll = Join-Path $build 'CompanionNativeOverlay.dll'
$dllHash = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
$environmentScript = Join-Path $build 'harness-toolchain-env.cmd'
Set-Content -LiteralPath $environmentScript -Encoding ASCII -Value @("@call `"$vcvars`" >nul",'@set')
cmd.exe /d /c "call `"$environmentScript`"" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1],$matches[2],'Process') }
}
$common = @('/nologo','/std:c++20','/EHsc','/MT','/O2','/W4','/WX','/utf-8','/DUNICODE','/D_UNICODE','/DWIN32_LEAN_AND_MEAN','/DNOMINMAX',"/external:I$deps",'/external:W0',"/I$root/src")
Push-Location $build
try {
    & cl.exe @common "$root/src/harness.cpp" /link /SUBSYSTEM:WINDOWS /OUT:CompanionOverlayHarness.exe d3d11.lib dxgi.lib advapi32.lib user32.lib shell32.lib
    if ($LASTEXITCODE -ne 0) { throw 'Isolated harness compilation failed' }
    & cl.exe @common "$root/tests/harness_display_tests.cpp" /link /OUT:HarnessDisplayTests.exe user32.lib
    if ($LASTEXITCODE -ne 0) { throw 'Harness display test compilation failed' }
    & ./HarnessDisplayTests.exe
    if ($LASTEXITCODE -ne 0) { throw 'Harness display parameter tests failed' }
} finally { Pop-Location }
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -ne $dllHash) { throw 'Product DLL changed during harness-only build' }
Get-FileHash -LiteralPath "$build/CompanionOverlayHarness.exe",$dll -Algorithm SHA256 | Format-List Path,Hash
