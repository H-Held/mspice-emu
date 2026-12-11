#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Bundles shared libraries for the Linux package (emu#018 R8), called by
# scripts/package.sh on a Debian or Ubuntu build host:
#   scripts/bundle-libs.sh <lib dir> <licence dir> <program>...
# Every library a program loads (ldd), except the base system (glibc,
# libstdc++, libgcc), is copied into <lib dir>. The programs get the run path
# $ORIGIN/<path to lib dir>, each library $ORIGIN (patchelf). Per library the
# Debian package's copyright file goes to <licence dir>/<package>.copyright;
# <licence dir>/libraries.md lists library, package, version and source
# package; <licence dir>/sources.txt lists "<source package>=<version>" (one
# per line, sorted) for the source archive.
# Needs: ldd, patchelf, dpkg-query. MSPICE_EMU_DOC_ROOT: folder of the
# copyright files instead of /usr/share/doc (tests).
set -euo pipefail

fail() { echo "bundle-libs: $*" >&2; exit 1; }

[ "$#" -ge 3 ] || fail "usage: bundle-libs.sh <lib dir> <licence dir> <program>..."
libdir=$1
licdir=$2
shift 2
for tool in ldd patchelf dpkg-query; do
  command -v "$tool" >/dev/null || fail "$tool not found (build host: Ubuntu 22.04 with patchelf)"
done
mkdir -p "$libdir" "$licdir"

# Base system: present on every Ubuntu 22.04 and later (R8).
system() {
  case "$1" in
    linux-vdso.so.* | ld-linux-x86-64.so.* | libc.so.6 | libm.so.6 | libpthread.so.0 | \
      libdl.so.2 | librt.so.1 | libutil.so.1 | libresolv.so.2 | libstdc++.so.6 | libgcc_s.so.1)
      return 0 ;;
  esac
  return 1
}

# dpkg records some files under /lib, some under /usr/lib (usrmerge).
owner() {
  local path=$1 real
  real=$(readlink -f "$path")
  for candidate in "$path" "$real" "${real#/usr}" "/usr$real"; do
    dpkg-query -S "$candidate" 2>/dev/null | head -n 1 | cut -d: -f1 && return 0
  done
  return 1
}

for program in "$@"; do
  [ -f "$program" ] || fail "$program not found"
  # ldd: "<name> => <path> (<address>)" or "<name> => not found".
  out=$(ldd "$program") || fail "ldd $program failed"
  while read -r name arrow path _; do
    [ "$arrow" = "=>" ] || continue
    system "$name" && continue
    [ "$path" != "not" ] || fail "$program needs $name, not found on the build host"
    [ -e "$libdir/$name" ] && continue
    cp -L "$path" "$libdir/$name"
    chmod 644 "$libdir/$name"
    package=$(owner "$path") || fail "$name ($path): no Debian package owns it"
    version=$(dpkg-query -W -f '${Version}' "$package")
    source=$(dpkg-query -W -f '${source:Package}=${source:Version}' "$package")
    copyright="${MSPICE_EMU_DOC_ROOT:-/usr/share/doc}/${package%%:*}/copyright"
    [ -f "$copyright" ] || fail "$name: licence text $copyright missing"
    cp "$copyright" "$licdir/${package%%:*}.copyright"
    printf '%s\t%s\t%s\t%s\n' "$name" "${package%%:*}" "$version" "$source" >>"$licdir/.rows"
  done <<<"$out"
done

for program in "$@"; do
  rel=$(realpath --relative-to="$(dirname "$program")" "$libdir")
  patchelf --set-rpath "\$ORIGIN/$rel" "$program"
done
for lib in "$libdir"/*; do
  [ -f "$lib" ] && patchelf --set-rpath '$ORIGIN' "$lib"
done

{
  echo "# Bundled libraries"
  echo
  echo "Loaded by the programs in \`emulators/\` from \`emulators/lib/\` (run path"
  echo "\`\$ORIGIN\`). Licence: the \`<package>.copyright\` file next to this one."
  echo "Source: the source archive, \`upstream/libs/\`."
  echo
  echo "| Library | Package | Version | Source package |"
  echo "|---|---|---|---|"
  if [ -f "$licdir/.rows" ]; then
    LC_ALL=C sort "$licdir/.rows" | while IFS=$'\t' read -r name package version source; do
      echo "| \`$name\` | $package | $version | ${source%%=*} ${source#*=} |"
    done
  fi
} >"$licdir/libraries.md"
if [ -f "$licdir/.rows" ]; then
  cut -f4 "$licdir/.rows" | LC_ALL=C sort -u >"$licdir/sources.txt"
else
  : >"$licdir/sources.txt"
fi
rm -f "$licdir/.rows"
