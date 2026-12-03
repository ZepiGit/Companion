# LoL Companion: live build folder and launcher.
# Fixed path of the always-current exe:
#   <repo>\%OUT%\lol-companion.exe
# plus WebView2Loader.dll (required sibling) and %OUT%\LoL Companion (latest).lnk
#
# The overlay process is the same exe started with its `overlay` subcommand:
# the live folder and every fresh build-<nr> archive contain one executable
# plus the assets. A companion-overlay.exe left in the live folder by an older
# build is unused (the app spawns itself) and is reported, never deleted.
#
# Shippable exe: npm run live:build (release build of the app, then this
# script -Sync).
#
# -Sync              copies the newest exe found into the live folder
#                    (build number, versioned copy, DLL, shortcut)
# -RecreateShortcut  recreates the .lnk pointing at the live exe (stable path)
# -ResolveOnly       shows source and live path, starts nothing
# no flags           -Sync, then starts the live exe
param(
    [switch]$Sync,
    [switch]$RecreateShortcut,
    [switch]$ResolveOnly
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$outDir = Join-Path $repoRoot "%OUT%"
$liveExe = Join-Path $outDir "lol-companion.exe"
$liveDll = Join-Path $outDir "WebView2Loader.dll"
$lnkPath = Join-Path $outDir "LoL Companion (latest).lnk"

function Get-SearchRoots {
    # The Dioxus app redirects its target dir to <repo>\target, so a release
    # build from crates/companion-app lands in the roots below. A `dx bundle`
    # drops the same exe into its project output folder.
    @(
        (Join-Path $repoRoot "target\release"),
        (Join-Path $repoRoot "target\x86_64-pc-windows-msvc\release"),
        (Join-Path $repoRoot "target\x86_64-pc-windows-gnu\release"),
        (Join-Path $repoRoot "target\dx\companion-app\release\desktop"),
        $outDir
    ) | Where-Object { Test-Path $_ -PathType Container }
}

function Find-AllCompanionExes {
    Get-SearchRoots | ForEach-Object {
        Get-ChildItem -Path $_ -Filter "lol-companion*.exe" -Recurse -File -ErrorAction SilentlyContinue
    }
}

function Find-NewestSource {
    # Never use the live copy or the archive folders as a source, or the sync
    # would feed itself (OUT/build-N/lol-companion.exe matches the filter).
    Find-AllCompanionExes |
        Where-Object { $_.FullName -ne $liveExe -and -not $_.FullName.StartsWith($outDir) } |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
}

function Get-NextBuildNumber {
    $nums = @()
    if (Test-Path $outDir) {
        Get-ChildItem -Path $outDir -Directory -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.Name -match '^build-(\d+)$') { $nums += [int]$Matches[1] }
        }
    }
    Find-AllCompanionExes | ForEach-Object {
        if ($_.Name -match 'build\.(\d+)\.exe$') { $nums += [int]$Matches[1] }
    }
    if ($nums.Count -eq 0) { return 1 }
    return (($nums | Measure-Object -Maximum).Maximum + 1)
}

function Get-BuildNumberFromName([string]$name) {
    if ($name -match 'build\.(\d+)\.exe$') { return [int]$Matches[1] }
    return $null
}

function Copy-LockedSafe([string]$from, [string]$to) {
    $dir = Split-Path $to -Parent
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $tmp = "$to.new"
    Copy-Item -LiteralPath $from -Destination $tmp -Force
    try {
        Move-Item -LiteralPath $tmp -Destination $to -Force
    } catch {
        Write-Warning "Konnte '$to' nicht ersetzen (Datei gesperrt?). Neue Datei liegt unter '$tmp'."
        throw
    }
}

function Write-LiveShortcut {
    if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
    if (-not (Test-Path $liveExe)) {
        throw "Live-Exe fehlt: $liveExe — zuerst -Sync ausfuehren."
    }
    $WshShell = New-Object -ComObject WScript.Shell
    $Shortcut = $WshShell.CreateShortcut($lnkPath)
    $Shortcut.TargetPath = $liveExe
    $Shortcut.WorkingDirectory = $outDir
    $Shortcut.IconLocation = "$liveExe,0"
    $Shortcut.Description = "LoL Companion — immer die neueste Exe aus dem Live-Ordner %OUT%"
    $Shortcut.Save()
    Write-Host "Shortcut: $lnkPath -> $liveExe"
}

function Sync-LiveBuild {
    $src = Find-NewestSource
    if (-not $src) {
        throw "Keine LoL Companion Exe gefunden. Zuerst bauen: npm run live:build"
    }
    $appCurrent = (Test-Path $liveExe) -and $src.LastWriteTime -le (Get-Item -LiteralPath $liveExe).LastWriteTime
    if ($appCurrent) {
        Write-Host "Live-Exe ist bereits aktuell: $liveExe"
        Write-Host "mtime : $((Get-Item -LiteralPath $liveExe).LastWriteTime)"
        Write-LiveShortcut
        return
    }


    # One version source: the app crate's manifest, which the exe embeds as
    # CARGO_PKG_VERSION.
    $version = "0.2.0"
    $appManifest = Join-Path $repoRoot "crates\companion-app\Cargo.toml"
    if (Test-Path $appManifest) {
        $m = Select-String -Path $appManifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($m) { $version = $m.Matches[0].Groups[1].Value }
    }

    $buildNr = Get-BuildNumberFromName $src.Name
    if (-not $buildNr) {
        $parent = Split-Path $src.DirectoryName -Leaf
        if ($parent -match '^build-(\d+)$') {
            $buildNr = [int]$Matches[1]
        } else {
            $buildNr = Get-NextBuildNumber
        }
    }

    if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }

    $buildDir = Join-Path $outDir "build-$buildNr"
    $versioned = Join-Path $src.DirectoryName "lol-companion-v$version-build.$buildNr.exe"

    Write-Host "Quelle: $($src.FullName)"
    Write-Host "mtime : $($src.LastWriteTime)"
    Write-Host "Build : $buildNr  Version: $version"

    Copy-LockedSafe $src.FullName $liveExe
    Copy-LockedSafe $src.FullName (Join-Path $buildDir "lol-companion.exe")
    # One executable ships: an older separate overlay exe in the live folder is
    # dead weight (the app spawns itself now). It stays until the user deletes
    # it; fresh build-<nr> folders never receive one.
    if (Test-Path (Join-Path $outDir "companion-overlay.exe")) {
        Write-Warning "companion-overlay.exe im Live-Ordner wird nicht mehr benoetigt (die App startet ihr Overlay als eigenen Prozess derselben Exe). Kann geloescht werden."
    }
    # Dioxus serves /assets/ from the folder beside the executable: the title
    # bar and the boot image request assets/brand-mark.svg, the picker the rank
    # files and the terminal CSS the two JetBrains Mono faces. A plain cargo
    # build does not copy them, so the live folder must carry them.
    $assetsSrc = Join-Path $repoRoot "crates\companion-app\assets"
    if (Test-Path $assetsSrc) {
        # Copy the CONTENTS: copying the directory into an existing "assets"
        # nests it as assets/assets on the second sync (and grows every run).
        foreach ($target in @($outDir, $buildDir)) {
            $dst = Join-Path $target "assets"
            New-Item -ItemType Directory -Force -Path $dst | Out-Null
            Copy-Item -Path (Join-Path $assetsSrc "*") -Destination $dst -Recurse -Force
        }
    } else {
        Write-Warning "assets-Ordner fehlt: $assetsSrc"
    }
    if ($src.FullName -ne $versioned -and $src.Name -eq "lol-companion.exe") {
        Copy-Item -LiteralPath $src.FullName -Destination $versioned -Force
    }

    $dllSrc = Join-Path $src.DirectoryName "WebView2Loader.dll"
    if (-not (Test-Path $dllSrc)) {
        $dllSrc = Join-Path $repoRoot "target\release\WebView2Loader.dll"
    }
    if (Test-Path $dllSrc) {
        Copy-Item -LiteralPath $dllSrc -Destination $liveDll -Force
        Copy-Item -LiteralPath $dllSrc -Destination (Join-Path $buildDir "WebView2Loader.dll") -Force
    } else {
        Write-Warning "WebView2Loader.dll nicht gefunden — Exe startet ohne Sibling oft nicht."
    }

    Write-LiveShortcut
    Write-Host "Live-Exe: $liveExe"
}

if ($RecreateShortcut -and -not $Sync) {
    Write-LiveShortcut
    exit 0
}

if ($ResolveOnly) {
    $src = Find-NewestSource
    Write-Host "Live : $liveExe$(if (Test-Path $liveExe) { '  mtime=' + (Get-Item $liveExe).LastWriteTime } else { '  (fehlt)' })"
    if ($src) {
        Write-Host "Quelle: $($src.FullName)"
        Write-Host "mtime : $($src.LastWriteTime)"
    } else {
        Write-Host "Quelle: keine"
    }
    exit 0
}

# Default and -Sync: update the live folder.
if ($Sync -or -not $RecreateShortcut) {
    try {
        Sync-LiveBuild
    } catch {
        if ($Sync) { throw }
        # Launch without a fresh source: use the existing live exe.
        if (-not (Test-Path $liveExe)) {
            Add-Type -AssemblyName System.Windows.Forms
            [System.Windows.Forms.MessageBox]::Show(
                "No LoL Companion build found. Build the app first (npm run live:build).",
                "LoL Companion") | Out-Null
            exit 1
        }
        Write-Warning $_.Exception.Message
    }
}

if ($Sync) { exit 0 }

Start-Process -FilePath $liveExe -WorkingDirectory $outDir
Write-Host "Launching $liveExe"
