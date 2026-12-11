# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Release package for Windows x86_64 (emu#018 R1, R5, R6):
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
# needs the filled downloads\ folder and writes to dist\:
#   mspice-emu-<version>-x86_64-pc-windows-msvc.zip
#     mspice-emu.exe, emulators\ (layout: docs/PACKAGE.md), examples\,
#     licenses\, manifest.json (version, SHA-256 and size per file, R6)
#   its line in dist\SHA256SUMS
# Inputs (the Windows QEMU and the example firmware are built on Linux, the
# same files for both packages):
#   downloads\esp32\qemu-win\      scripts/build-qemu-windows.sh
#   downloads\renode\              scripts\fetch-stm32.ps1 (Windows portable)
#   downloads\examples\esp32s3\, downloads\examples\stm32\f4\, \g0\
#                                  scripts/build-examples-esp32.sh, -stm32.sh
# Not on Windows (R1 table): simavr (atmega328p) and Verilator (rtl_verilator,
# emu#019). The source archive is the one of scripts/package.sh (Linux); it
# also holds the sources of the Windows QEMU DLLs.
# Never shipped: the ESP32-S3 ROM (R10, downloaded at the first start).
# Same commit and inputs give the same bytes (sorted entries, commit time).
# Needs: git, cargo (MSVC), Python 3 (`python` or `py -3`).
# $env:MSPICE_EMU_PACKAGE_BINARY = <path>: use this mspice-emu.exe instead of
# building it (tests). $env:MSPICE_EMU_PACKAGE_ANY_OS = 1: run on another OS
# (tests of the script logic only).
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Fail([string]$Text) {
    [Console]::Error.WriteLine("package: $Text")
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
# $IsWindows is missing in Windows PowerShell 5.1: there the OS is Windows.
# MSPICE_EMU_PACKAGE_ANY_OS=1: tests of the script logic on Linux (pwsh).
if ((Test-Path variable:IsWindows) -and -not $IsWindows -and -not $env:MSPICE_EMU_PACKAGE_ANY_OS) {
    Fail 'only Windows x86_64 is supported'
}
if ([Environment]::Is64BitOperatingSystem -eq $false) { Fail 'only x86_64 is supported' }
if (git status --porcelain) { Fail 'working tree not clean' }

$version = $null
$inPackage = $false
foreach ($line in Get-Content Cargo.toml) {
    if ($line -match '^\[') { $inPackage = ($line -eq '[workspace.package]') }
    elseif ($inPackage -and $line -match '^version\s*=\s*"(.*)"') { $version = $Matches[1]; break }
}
if (-not $version) { Fail 'no version in Cargo.toml' }
foreach ($tag in @(git tag --points-at HEAD)) {
    if ($tag -match '^v[0-9]' -and $tag -ne "v$version") {
        Fail "tag $tag does not match Cargo.toml $version"
    }
}
$epoch = [long](git log -1 --format=%ct)

$d = 'downloads'
# Need <path> <script>: input of the package, made by <script>.
function Need([string]$Path, [string]$Script) {
    if (-not (Test-Path -LiteralPath (Join-Path $d $Path))) { Fail "missing $d/$Path; run scripts/$Script" }
}
Need 'esp32/qemu-win/bin/qemu-system-xtensa.exe' 'build-qemu-windows.sh'
Need 'esp32/qemu-win/share/qemu' 'build-qemu-windows.sh'
Need 'esp32/qemu-win/licenses/libraries.md' 'build-qemu-windows.sh'
Need 'esp32/qemu-win/licenses/QEMU-COPYING.txt' 'build-qemu-windows.sh'
Need 'esp32/qemu-win/licenses/QEMU-COPYING.LIB.txt' 'build-qemu-windows.sh'
Need 'renode/renode.exe' 'fetch-stm32.ps1'
Need 'renode/Renode.deps.json' 'fetch-stm32.ps1'
Need 'examples/esp32s3/blink.bin' 'build-examples-esp32.sh'
Need 'examples/stm32/f4/blink.elf' 'build-examples-stm32.sh'
Need 'examples/stm32/g0/blink.elf' 'build-examples-stm32.sh'

$python = $null
foreach ($candidate in @(@('python'), @('py', '-3'), @('python3'))) {
    if (Get-Command $candidate[0] -ErrorAction SilentlyContinue) {
        & $candidate[0] @($candidate | Select-Object -Skip 1) -c 'import sys; sys.exit(sys.version_info < (3, 8))' 2>$null
        if ($LASTEXITCODE -eq 0) { $python = $candidate; break }
    }
}
if (-not $python) { Fail 'Python 3.8 or newer not found (python, py -3)' }

$binary = $env:MSPICE_EMU_PACKAGE_BINARY
if (-not $binary) {
    $old = $env:RUSTFLAGS
    # Paths remapped: no local paths of the build machine in the binary.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $env:RUSTFLAGS = "$old --remap-path-prefix=$cargoHome=cargo --remap-path-prefix=$root=mspice-emu".Trim()
    cargo build --release --locked -p mspice-emu
    $build = $LASTEXITCODE
    $env:RUSTFLAGS = $old
    if ($build -ne 0) { Fail 'cargo build failed' }
    $binary = 'target\release\mspice-emu.exe'
}
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { Fail "binary $binary not found" }

$platform = 'x86_64-pc-windows-msvc'
$name = "mspice-emu-$version-$platform"
$sourceName = "mspice-emu-$version-source"
$work = Join-Path ([IO.Path]::GetTempPath()) ("mspice-emu-package-" + [Guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null
try {
    # -------------------------------------------------------------- package
    $stage = Join-Path $work $name
    $e = Join-Path $stage 'emulators'
    $l = Join-Path $stage 'licenses'
    foreach ($dir in @($stage, $e, $l, (Join-Path $stage 'examples'), (Join-Path $e 'esp32/qemu'))) {
        New-Item -ItemType Directory -Force $dir | Out-Null
    }
    Copy-Item -LiteralPath $binary (Join-Path $stage 'mspice-emu.exe')
    foreach ($f in 'LICENSE', 'THIRD_PARTY.md', 'README.md', 'CHANGELOG.md') { Copy-Item $f $stage }
    # QEMU with its DLLs; data without the Espressif ROM images (R10).
    Copy-Item -Recurse (Join-Path $d 'esp32/qemu-win/bin') (Join-Path $e 'esp32/qemu/bin')
    Copy-Item -Recurse (Join-Path $d 'esp32/qemu-win/share') (Join-Path $e 'esp32/qemu/share')
    Get-ChildItem -Recurse -File (Join-Path $e 'esp32/qemu/share') -Filter 'esp32*_rom*.bin' | Remove-Item
    Copy-Item -Recurse (Join-Path $d 'renode') (Join-Path $e 'renode')
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $e 'renode/.mspice-sha256')
    # Built example firmware only (no build folders or logs); no AVR on Windows.
    foreach ($sub in 'esp32s3', 'stm32/f4', 'stm32/g0') {
        $from = Join-Path $d "examples/$sub"
        if (-not (Test-Path -LiteralPath $from)) { continue }
        $to = Join-Path $stage "examples/$sub"
        New-Item -ItemType Directory -Force $to | Out-Null
        Get-ChildItem -File -LiteralPath $from |
            Where-Object { $_.Extension -in '.elf', '.hex', '.bin' } |
            ForEach-Object { Copy-Item -LiteralPath $_.FullName $to }
    }

    Copy-Item LICENSE (Join-Path $l 'mspice-emu-GPL-2.0-or-later.txt')
    Copy-Item (Join-Path $d 'esp32/qemu-win/licenses/QEMU-COPYING.txt') $l
    Copy-Item (Join-Path $d 'esp32/qemu-win/licenses/QEMU-COPYING.LIB.txt') $l
    New-Item -ItemType Directory -Force (Join-Path $l 'qemu-dlls') | Out-Null
    Get-ChildItem -LiteralPath (Join-Path $d 'esp32/qemu-win/licenses') |
        Where-Object { $_.Name -notlike 'QEMU-COPYING*' } |
        ForEach-Object { Copy-Item -Recurse -LiteralPath $_.FullName (Join-Path $l 'qemu-dlls') }
    $readme = @"
# Licences of mspice-emu $version ($platform)

| Part | Licence | Text |
|---|---|---|
| ``mspice-emu.exe`` | GPL-2.0-or-later | ``mspice-emu-GPL-2.0-or-later.txt`` |
| ``emulators/esp32/qemu/`` (QEMU, Espressif fork, with the patches in ``qemu/`` of the source) | GPL-2.0, some files GPL-2.0-only; parts LGPL-2.1 | ``QEMU-COPYING.txt``, ``QEMU-COPYING.LIB.txt`` |
| ``emulators/esp32/qemu/bin/*.dll`` (MinGW-w64 libraries of QEMU) | per library | ``qemu-dlls/libraries.md``, ``qemu-dlls/<package>/`` |
| ``emulators/renode/`` (Renode portable with its .NET runtime) | MIT; bundled parts: own licences | ``emulators/renode/licenses/`` |
| ``examples/`` (built example firmware) | see ``THIRD_PARTY.md`` (libraries of the toolchains and ESP-IDF) | ``THIRD_PARTY.md`` |

Source: ``SOURCE.md``. Versions and SHA-256: ``THIRD_PARTY.md``.
"@
    [IO.File]::WriteAllText((Join-Path $l 'README.md'), ($readme -replace "`r`n", "`n") + "`n")
    $source = @"
# Source code

The complete corresponding source of this package is the archive
``$sourceName.zip``, published next to this package
(<https://github.com/H-Held/mspice-emu/releases/tag/v$version>). It holds
the mspice-emu repository at the commit of this package (with the QEMU
patches in ``qemu/``), the unchanged upstream source archive of QEMU and the
source packages of the QEMU DLLs (``upstream/windows/``); the scripts in
``scripts/`` rebuild every shipped program from them.

Written offer: for three years after this release, anyone can get the same
source on a physical medium for no more than the cost of copying, by opening
an issue at <https://github.com/H-Held/mspice-emu/issues>.
"@
    [IO.File]::WriteAllText((Join-Path $l 'SOURCE.md'), ($source -replace "`r`n", "`n") + "`n")
    # R5: no RTL model program in the package.
    if (Get-ChildItem -Recurse -LiteralPath $stage -Filter 'mspice-rtl*') { Fail 'mspice-rtl must not be shipped' }

    $zip = Join-Path $work "$name.zip"
    & $python[0] @($python | Select-Object -Skip 1) -I scripts/package_zip.py $stage $zip $epoch manifest mspice-emu $version $platform
    if ($LASTEXITCODE -ne 0) { Fail 'package_zip.py failed' }

    # --------------------------------------------------------------- output
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    Move-Item -Force $zip (Join-Path $dist "$name.zip")
    # .NET instead of Get-FileHash: the cmdlet is missing when PSModulePath points to
    # PowerShell 7 modules (seen on Windows CI runners).
    $sha = [Security.Cryptography.SHA256]::Create()
    $in = [IO.File]::OpenRead((Join-Path $dist "$name.zip"))
    try { $hash = -join ($sha.ComputeHash($in) | ForEach-Object { $_.ToString('x2') }) }
    finally { $in.Dispose(); $sha.Dispose() }
    $sums = Join-Path $dist 'SHA256SUMS'
    $lines = @()
    if (Test-Path -LiteralPath $sums) {
        $lines = @([IO.File]::ReadAllLines($sums) | Where-Object { $_ -and -not $_.EndsWith("  $name.zip") })
    }
    $lines += "$hash  $name.zip"
    $sorted = [string[]]$lines
    [Array]::Sort($sorted, [Comparison[string]] {
            param($a, $b) [string]::CompareOrdinal(($a -split '  ', 2)[1], ($b -split '  ', 2)[1])
        })
    [IO.File]::WriteAllText($sums, (($sorted -join "`n") + "`n"))
    [Console]::Out.WriteLine("dist/$name.zip")
} finally {
    Remove-Item -Recurse -Force $work
}
