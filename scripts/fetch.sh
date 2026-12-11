#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/fetch.sh <url> <sha256> <dest>
#
# Downloads <url> to <dest> and checks its SHA-256. <dest> must be inside
# downloads/ (relative to the current folder, the repository root). A file
# with the right hash is not downloaded again. A wrong hash deletes <dest>.
# Needs curl and sha256sum or shasum.

set -u

fail() {
    status=$1
    shift
    printf 'error %s\n' "$*" >&2
    exit "$status"
}

[ "$#" -eq 3 ] || fail 2 "FETCH000: usage: fetch.sh <url> <sha256> <dest>"
url=$1
expected=$2
dest=$3

case $expected in
    *[!0-9a-f]* | '') fail 2 "FETCH000: sha256 must be 64 lowercase hex digits" ;;
esac
[ "${#expected}" -eq 64 ] || fail 2 "FETCH000: sha256 must be 64 lowercase hex digits"

case /$dest/ in
    */../* | */./*) fail 1 "FETCH003: destination must be inside downloads/" ;;
esac
case $dest in
    */) fail 1 "FETCH003: destination must be inside downloads/" ;;
    downloads/?*) ;;
    *) fail 1 "FETCH003: destination must be inside downloads/" ;;
esac

hash_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

if [ -f "$dest" ] && [ "$(hash_of "$dest")" = "$expected" ]; then
    printf 'fetch: %s already present\n' "$dest"
    exit 0
fi

mkdir -p "$(dirname "$dest")" || fail 1 "FETCH002: download failed for $url"
part=$dest.part
rm -f "$part"
if ! curl --fail --silent --show-error --location --output "$part" "$url" 2>/dev/null; then
    rm -f "$part"
    fail 1 "FETCH002: download failed for $url"
fi

got=$(hash_of "$part")
if [ "$got" != "$expected" ]; then
    rm -f "$part" "$dest"
    fail 1 "FETCH001: sha256 mismatch for $dest: expected $expected, got $got"
fi
mv -f "$part" "$dest"
printf 'fetch: %s downloaded\n' "$dest"
