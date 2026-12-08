# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: pwsh scripts/fetch-avr.ps1   (from the repository root)
#
# simavr builds on Linux only. On Windows this runs scripts/fetch-avr.sh in
# WSL; mspice-emu must then run in WSL too.

$ErrorActionPreference = 'Stop'
if (-not (Get-Command wsl -ErrorAction SilentlyContinue)) {
    [Console]::Error.WriteLine('error FETCH006: target atmega328p needs Linux or WSL')
    exit 1
}
wsl sh scripts/fetch-avr.sh
exit $LASTEXITCODE
