# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: pwsh scripts/fetch.ps1 <url> <sha256> <dest>
#
# Same rules, texts and exit codes as scripts/fetch.sh. <dest> must be inside
# downloads/ (relative to the current folder, the repository root).

$ErrorActionPreference = 'Stop'

function Fail([int] $Status, [string] $Text) {
    [Console]::Error.WriteLine("error $Text")
    exit $Status
}

if ($args.Count -ne 3) { Fail 2 'FETCH000: usage: fetch.sh <url> <sha256> <dest>' }
$url = [string] $args[0]
$expected = [string] $args[1]
$dest = [string] $args[2]

if ($expected -cnotmatch '^[0-9a-f]{64}$') {
    Fail 2 'FETCH000: sha256 must be 64 lowercase hex digits'
}

$parts = $dest -split '[\\/]'
if ($parts -contains '..' -or $parts -contains '.' -or $parts[0] -ne 'downloads' -or $parts.Count -lt 2 -or $parts[-1] -eq '') {
    Fail 1 'FETCH003: destination must be inside downloads/'
}

function Get-Sha256([string] $Path) {
    (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

if ((Test-Path -LiteralPath $dest -PathType Leaf) -and ((Get-Sha256 $dest) -eq $expected)) {
    Write-Output "fetch: $dest already present"
    exit 0
}

$part = "$dest.part"
try {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    Invoke-WebRequest -Uri $url -OutFile $part -UseBasicParsing
} catch {
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    Fail 1 "FETCH002: download failed for $url"
}

$got = Get-Sha256 $part
if ($got -ne $expected) {
    Remove-Item -LiteralPath $part, $dest -Force -ErrorAction SilentlyContinue
    Fail 1 "FETCH001: sha256 mismatch for ${dest}: expected $expected, got $got"
}
Move-Item -LiteralPath $part -Destination $dest -Force
Write-Output "fetch: $dest downloaded"
