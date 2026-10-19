param([switch]$SkipTests,[switch]$NativeOnly)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$deps = Join-Path $root '.deps'
$build = Join-Path $root 'build'
New-Item -ItemType Directory -Force $deps,$build | Out-Null
foreach ($dependency in (Get-Content -LiteralPath (Join-Path $root 'dependencies.json') -Raw | ConvertFrom-Json)) {
    $archive = Join-Path $deps $dependency.file
    if (-not (Test-Path -LiteralPath $archive)) { Invoke-WebRequest -Uri $dependency.url -OutFile $archive }
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $dependency.sha256) { throw "Dependency hash mismatch: $($dependency.name)" }
    if ($dependency.directory) { Expand-Archive -LiteralPath $archive -DestinationPath $deps -Force }
}
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path -LiteralPath $vcvars)) { throw 'Visual Studio 2022 Build Tools with C++ x64 required' }
$environmentScript = Join-Path $build 'toolchain-env.cmd'
Set-Content -LiteralPath $environmentScript -Encoding ASCII -Value @("@call `"$vcvars`" >nul",'@set')
cmd.exe /d /c "call `"$environmentScript`"" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1],$matches[2],'Process') }
}
$imgui = Join-Path $deps 'imgui-1.91.9b'
$minhook = Join-Path $deps 'minhook-1.3.4'
$safeBackend = Join-Path $build 'imgui_impl_dx11_companion.cpp'
& "$root/tools/prepare-imgui.ps1" -Upstream "$imgui/backends/imgui_impl_dx11.cpp" -Output $safeBackend
$common = @('/nologo','/std:c++20','/EHsc','/MT','/O2','/W4','/WX','/utf-8','/DUNICODE','/D_UNICODE','/DWIN32_LEAN_AND_MEAN','/DNOMINMAX',"/external:I$deps",'/external:W0', "/I$root/src")
function Invoke-Compiler([string[]]$CompilerArguments) {
    & cl.exe @CompilerArguments
    if ($LASTEXITCODE -ne 0) { throw "Native compilation failed ($LASTEXITCODE)" }
}
Push-Location $build
try {
    $minhookSources = @("$minhook/src/buffer.c","$minhook/src/hook.c","$minhook/src/trampoline.c","$minhook/src/hde/hde64.c")
    foreach ($source in $minhookSources) {
        $object = 'mh-' + [IO.Path]::GetFileNameWithoutExtension($source) + '.obj'
        & cl.exe /nologo /MT /O2 /W3 /c "/I$minhook/include" "/Fo$object" $source
        if ($LASTEXITCODE -ne 0) { throw 'MinHook C compilation failed' }
    }
    $imguiSources = @("$imgui/imgui.cpp","$imgui/imgui_draw.cpp","$imgui/imgui_tables.cpp","$imgui/imgui_widgets.cpp",$safeBackend)
    if (-not $NativeOnly) {
        Invoke-Compiler ($common + @('/LD',"/I$minhook/include","/I$imgui","/I$imgui/backends","$root/src/hook.cpp") + $imguiSources + @('mh-buffer.obj','mh-hook.obj','mh-trampoline.obj','mh-hde64.obj','/link','/OUT:CompanionOverlay.dll','d3d11.lib','dxgi.lib','d3dcompiler.lib','advapi32.lib','user32.lib','shell32.lib'))
        Invoke-Compiler ($common + @("$root/src/harness.cpp",'/link','/SUBSYSTEM:WINDOWS','/OUT:CompanionOverlayHarness.exe','d3d11.lib','dxgi.lib','advapi32.lib','user32.lib','shell32.lib'))
        Invoke-Compiler ($common + @("$root/src/injector.cpp",'/link','/SUBSYSTEM:CONSOLE','/OUT:CompanionOverlayInjector.exe','advapi32.lib','user32.lib','shell32.lib'))
    }
    Invoke-Compiler ($common + @('/LD',"/I$minhook/include","/I$imgui","/I$imgui/backends","$root/src/game_hook.cpp") + $imguiSources + @('mh-buffer.obj','mh-hook.obj','mh-trampoline.obj','mh-hde64.obj','/link','/OUT:CompanionNativeOverlay.dll','d3d11.lib','dxgi.lib','d3dcompiler.lib','bcrypt.lib','advapi32.lib','user32.lib','shell32.lib'))
    Invoke-Compiler ($common + @("$root/src/native_injector.cpp",'/link','/SUBSYSTEM:CONSOLE','/OUT:CompanionNativeInjector.exe','bcrypt.lib','advapi32.lib','user32.lib','shell32.lib'))
    Copy-Item -LiteralPath "$root/tests/fixtures/valid-snapshot.json" -Destination "$build/valid-snapshot.json" -Force
    New-Item -ItemType Directory -Force "$build/licenses" | Out-Null
    Get-ChildItem -LiteralPath "$root/licenses" -File | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination "$build/licenses/$($_.Name)" -Force }
    if (-not $SkipTests) {
        Invoke-Compiler ($common + @("$root/tests/model_tests.cpp",'/link','/OUT:NativeOverlayTests.exe'))
        & ./NativeOverlayTests.exe
        if ($LASTEXITCODE -ne 0) { throw 'Native overlay model tests failed' }
        Invoke-Compiler ($common + @("$root/tests/native_tests.cpp",'/link','/OUT:NativeGraphicsTests.exe','d3d11.lib','dxgi.lib','d3dcompiler.lib','bcrypt.lib','advapi32.lib','user32.lib','shell32.lib'))
        & ./NativeGraphicsTests.exe
        if ($LASTEXITCODE -ne 0) { throw 'Native graphics tests failed' }
        Invoke-Compiler ($common + @('/DCOMPANION_DX11_FONT_FAILURE_TEST','/DCOMPANION_DX11_MAP_FAILURE_TEST',"/I$imgui","/I$imgui/backends","$root/tests/font_failure_tests.cpp") + $imguiSources + @('/link','/OUT:NativeFontFailureTests.exe','d3d11.lib','dxgi.lib','d3dcompiler.lib','user32.lib'))
        & ./NativeFontFailureTests.exe
        if ($LASTEXITCODE -ne 0) { throw 'Native font-failure subprocess failed' }
        Invoke-Compiler ($common + @("$root/tests/harness_display_tests.cpp",'/link','/OUT:HarnessDisplayTests.exe','user32.lib'))
        & ./HarnessDisplayTests.exe
        if ($LASTEXITCODE -ne 0) { throw 'Harness display parameter tests failed' }
    }
} finally { Pop-Location }
Get-FileHash -LiteralPath "$build/CompanionOverlay.dll","$build/CompanionOverlayHarness.exe","$build/CompanionOverlayInjector.exe","$build/CompanionNativeOverlay.dll","$build/CompanionNativeInjector.exe" -Algorithm SHA256 | Select-Object Path,Hash
