# Developer-side build. The exported application needs no shell or toolchain.
# Run with Windows PowerShell 5.1 or PowerShell 7 in an x64 Windows MSVC development environment.
param(
    [switch]$IncludeBgm
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$name = 'FlightRoguelike-Release-Windows-x64'
$out = Join-Path $repo "dist/$name"
$previousFlags = $env:RUSTFLAGS
$previousEncoded = $env:CARGO_ENCODED_RUSTFLAGS
$stage = $null
Push-Location (Join-Path $repo game)
try {
    # Keep the static CRT artifacts separate from the regular developer build.
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:RUSTFLAGS = '-C target-feature=+crt-static -C strip=symbols'
    cargo build --locked --release --features standalone --bin openthunder --target-dir target/portable
    if ($LASTEXITCODE -ne 0) { throw 'Portable build failed' }
    $exe = (Resolve-Path 'target/portable/release/openthunder.exe').Path

    $dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
    if (!$dumpbin) {
        $finder = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
        $dumpbin = & $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC/Tools/MSVC/*/bin/Hostx64/x64/dumpbin.exe' | Select-Object -First 1
    }
    if (!$dumpbin) { throw 'MSVC dumpbin.exe not found' }
    $headers = & $dumpbin /nologo /headers $exe
    if ($LASTEXITCODE -ne 0 -or !($headers -match '8664 machine') -or !($headers -match '2 subsystem \(Windows GUI\)')) {
        throw 'Expected a Windows x64 desktop executable'
    }
    $imports = & $dumpbin /nologo /dependents $exe
    if ($LASTEXITCODE -ne 0 -or !($imports -match 'kernel32\.dll')) { throw 'Cannot verify imports' }
    $extra = $imports | ForEach-Object { $_.Trim() } | Where-Object {
        $_ -match '\.dll$' -and ($_ -match '^(vcruntime|msvcp|msvcr\d|python|std-|api-ms-win-crt-)' -or
            ($_ -notmatch '^api-ms-win-' -and !(Test-Path -LiteralPath (Join-Path "$env:SystemRoot/System32" $_))))
    }
    if ($extra) { throw "Unexpected DLL dependencies: $extra" }

    # Stage only the app, optional shortcuts and notices. Never zip a prior
    # release directory, which might contain someone's settings or local data.
    $cache = (Resolve-Path -LiteralPath 'target/portable').Path
    $stage = New-Item -ItemType Directory -Path "$cache/package-$([guid]::NewGuid().ToString('N'))"
    $pkg = New-Item -ItemType Directory -Path "$stage/$name"
    $licenses = New-Item -ItemType Directory -Path "$pkg/licenses"
    Copy-Item -LiteralPath $exe -Destination "$pkg/FlightRoguelike.exe"
    New-Item -ItemType Directory -Path "$pkg/bgm" | Out-Null
    Copy-Item -LiteralPath "$repo/bgm/README.md" -Destination "$pkg/bgm"
    if ($IncludeBgm) {
        $mp3s = Get-ChildItem -LiteralPath "$repo/bgm" -Filter '*.mp3' -File
        if (!$mp3s) { throw "No MP3 files found in $repo/bgm" }
        foreach ($mp3 in $mp3s) {
            Copy-Item -LiteralPath $mp3.FullName -Destination "$pkg/bgm"
        }
    }
    Copy-Item -Path "$PSScriptRoot/windows/*.cmd", "$PSScriptRoot/windows/*.txt" -Destination $pkg.FullName
    Copy-Item -LiteralPath LICENSE -Destination "$pkg/LICENSE.txt"
    Copy-Item -LiteralPath 'art/fonts/OFL.txt' -Destination "$licenses/NotoSansSC-OFL.txt"
    $vendor = Join-Path $repo 'third_party/wt-unpack'
    Copy-Item -LiteralPath "$vendor/LICENSE-APACHE", "$vendor/LICENSE-MIT", "$vendor/src/sound/LICENSE-vgmstream" -Destination $licenses.FullName
    Copy-Item -LiteralPath "$vendor/csrc/acl/LICENSE" -Destination "$licenses/ACL.txt"
    Copy-Item -LiteralPath "$vendor/csrc/acl/external/rtm/LICENSE" -Destination "$licenses/RTM.txt"
    if (Test-Path -LiteralPath $out) {
        Remove-Item -LiteralPath $out -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    Copy-Item -Path "$pkg/*" -Destination $out -Force -Recurse
    if (Test-Path -LiteralPath "$out.zip") {
        Remove-Item -LiteralPath "$out.zip" -Force
    }
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::Open("$out.zip", [IO.Compression.ZipArchiveMode]::Create, [Text.Encoding]::UTF8)
    try {
        $stagePrefix = ((Resolve-Path -LiteralPath $stage.FullName).Path.TrimEnd('\', '/') + '\')
        foreach ($file in (Get-ChildItem -LiteralPath $pkg.FullName -Recurse -File)) {
            $entryName = $file.FullName.Substring($stagePrefix.Length).Replace('\', '/')
            $level = if ($file.Extension -ieq '.mp3') {
                [IO.Compression.CompressionLevel]::NoCompression
            } else {
                [IO.Compression.CompressionLevel]::Optimal
            }
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file.FullName, $entryName, $level) | Out-Null
        }
    } finally {
        $zip.Dispose()
    }
    $distPrefix = ((Resolve-Path -LiteralPath (Split-Path $out)).Path.TrimEnd('\', '/') + '\')
    $hashes = Get-FileHash -Algorithm SHA256 -LiteralPath "$out.zip", "$out/FlightRoguelike.exe"
    $hashes | ForEach-Object {
        $rel = $_.Path
        if ($rel.StartsWith($distPrefix, [StringComparison]::OrdinalIgnoreCase)) {
            $rel = $rel.Substring($distPrefix.Length)
        }
        "$($_.Hash)  $($rel.Replace('\','/'))"
    } | Set-Content -LiteralPath "$out.sha256.txt" -Encoding ascii
    Get-Item -LiteralPath "$out.zip", "$out/FlightRoguelike.exe", "$out.sha256.txt" | Select-Object FullName, Length
} finally {
    $env:RUSTFLAGS = $previousFlags
    $env:CARGO_ENCODED_RUSTFLAGS = $previousEncoded
    Pop-Location
    if ($stage) {
        $path = (Resolve-Path -LiteralPath $stage.FullName).Path
        if ((Split-Path -Parent $path) -eq $cache -and (Split-Path -Leaf $path) -match '^package-[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $path -Recurse -Force
        }
    }
}
