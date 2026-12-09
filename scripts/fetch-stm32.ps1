# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: pwsh scripts/fetch-stm32.ps1   (from the repository root, Windows)
#
# Same as scripts/fetch-stm32.sh with the Windows builds: Renode 1.17.1
# portable (zip, top folder renode_1.17.1-portable/) to downloads/renode/,
# Arm GNU Toolchain 15.2.Rel1 mingw-w64 x86_64 (zip, no top folder) to
# downloads/arm-none-eabi/. Not run on Windows yet (emu#007 SUMMARY).

$ErrorActionPreference = 'Stop'

function Fail([string] $Text) {
    [Console]::Error.WriteLine("error $Text")
    exit 1
}

$renodeUrl = 'https://github.com/renode/renode/releases/download/v1.17.1/renode-1.17.1.windows-portable.zip'
$renodeSha = '226e7f984e9532847733ef3befe11063a225991e6ad7e7c1423d1f59edf2e744'
$gccUrl = 'https://developer.arm.com/-/media/Files/downloads/gnu/15.2.rel1/binrel/arm-gnu-toolchain-15.2.rel1-mingw-w64-x86_64-arm-none-eabi.zip'
$gccSha = '7936cac895611023ffb22a64b8e426098c7104cb689778c1894572ca840b9ece'

if (-not (Test-Path 'renode/mspice.resc')) { Fail 'FETCH003: run from the repository root' }

$d = 'downloads/stm32'
& pwsh scripts/fetch.ps1 $renodeUrl $renodeSha "$d/renode-1.17.1.windows-portable.zip"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& pwsh scripts/fetch.ps1 $gccUrl $gccSha "$d/arm-gnu-toolchain-15.2.rel1-mingw-w64-x86_64-arm-none-eabi.zip"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Fresh copy unless the stamp names the same archive. $Inner: top folder of
# the zip ('' if none).
function Unpack([string] $Archive, [string] $Dest, [string] $Sha, [string] $Inner) {
    $stamp = Join-Path $Dest '.mspice-sha256'
    if ((Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq $Sha)) {
        Write-Output "fetch-stm32: $Dest already unpacked"
        return
    }
    if (Test-Path $Dest) { Remove-Item -Recurse -Force $Dest }
    $tmp = "$Dest.unpack"
    if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
    try {
        Expand-Archive -Path $Archive -DestinationPath $tmp
    } catch {
        Fail "FETCH004: cannot unpack $Archive"
    }
    Move-Item (Join-Path $tmp $Inner) $Dest
    if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
    Set-Content -Path $stamp -Value $Sha
}

Unpack "$d/renode-1.17.1.windows-portable.zip" 'downloads/renode' $renodeSha 'renode_1.17.1-portable'
Unpack "$d/arm-gnu-toolchain-15.2.rel1-mingw-w64-x86_64-arm-none-eabi.zip" 'downloads/arm-none-eabi' $gccSha ''
Write-Output 'fetch-stm32: downloads/renode/renode.exe and downloads/arm-none-eabi/bin ready'
