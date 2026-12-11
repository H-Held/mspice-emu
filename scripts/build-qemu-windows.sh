#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Usage: sh scripts/build-qemu-windows.sh    (from the repository root, Linux
#        x86_64 with Docker)
#
# Windows x64 QEMU for the package (emu#018 R1, R8): cross build with
# MinGW-w64 in a pinned Fedora container, the same source, hooks and patches
# as scripts/build-qemu.sh (MSPICE_QEMU_CROSS). Writes
#   downloads/esp32/qemu-win/bin/qemu-system-xtensa.exe and the DLLs it needs
#   downloads/esp32/qemu-win/share/qemu/          (data; ROM only for tests)
#   downloads/esp32/qemu-win/licenses/            (QEMU-COPYING*.txt, licence
#                                                  files per package,
#                                                  libraries.md: DLL, package,
#                                                  version, licence)
#   downloads/esp32/qemu-win-sources/             (source packages of the
#                                                  DLLs, for the source archive)
# Fedora has no MinGW libslirp: it is built from its pinned source release.
# Like scripts/build-qemu.sh, QEMU's configure fetches the meson subprojects
# it needs (keycodemapdb) with git.
# Needs: docker, the tools of scripts/fetch.sh.

set -u

fail() {
    printf 'error %s\n' "$*" >&2
    exit 1
}

IMAGE=fedora@sha256:f1a3fab47bcb3c3ddf3135d5ee7ba8b7b25f2e809a47440936212a3a50957f3d
SLIRP_URL=https://gitlab.freedesktop.org/slirp/libslirp/-/archive/v4.8.0/libslirp-v4.8.0.tar.gz
SLIRP_SHA=2a98852e65666db313481943e7a1997abff0183bd9bea80caec1b5da89fda28c

[ -d qemu/hooks ] || fail "FETCH003: run from the repository root"
command -v docker >/dev/null 2>&1 || fail "FETCH001: docker not found"

d=downloads/esp32
sh scripts/fetch.sh "$SLIRP_URL" "$SLIRP_SHA" "$d/libslirp-4.8.0.tar.gz" || exit 1

# The container runs as root (package install); the files go back to the
# caller at the end.
docker run --rm --network=host -v "$(pwd)":/src -w /src \
    -e HOST_IDS="$(id -u):$(id -g)" "$IMAGE" sh -eu -c '
d=downloads/esp32
mingw="mingw64-gcc mingw64-glib2 mingw64-pixman mingw64-libgcrypt mingw64-zlib mingw64-pkg-config"
dnf -q -y install gcc $mingw ninja-build meson python3 python3-tomli xz patch tar \
    diffutils findutils which curl git dnf-plugins-core rpm >/dev/null
root=/usr/x86_64-w64-mingw32/sys-root/mingw

# libslirp for MinGW (shared, into the MinGW sysroot of the container).
rm -rf /tmp/slirp && mkdir -p /tmp/slirp
tar -xzf "$d/libslirp-4.8.0.tar.gz" -C /tmp/slirp --strip-components=1
cat >/tmp/cross.txt <<EOF
[binaries]
c = '\''x86_64-w64-mingw32-gcc'\''
ar = '\''x86_64-w64-mingw32-ar'\''
strip = '\''x86_64-w64-mingw32-strip'\''
pkg-config = '\''x86_64-w64-mingw32-pkg-config'\''
windres = '\''x86_64-w64-mingw32-windres'\''
[host_machine]
system = '\''windows'\''
cpu_family = '\''x86_64'\''
cpu = '\''x86_64'\''
endian = '\''little'\''
EOF
(cd /tmp/slirp && meson setup b --cross-file /tmp/cross.txt --prefix="$root" \
    --default-library=shared && ninja -C b install) >"$d/libslirp-win-build.log" 2>&1 \
    || { echo "error FETCH005: libslirp build failed, see $d/libslirp-win-build.log" >&2; exit 1; }

MSPICE_QEMU_CROSS=x86_64-w64-mingw32 sh scripts/build-qemu.sh

# DLLs: every MinGW library the program needs, transitively, next to it.
out=$d/qemu-win
bin=$out/bin
todo="$bin/qemu-system-xtensa.exe"
while [ -n "$todo" ]; do
    next=
    for f in $todo; do
        for dll in $(x86_64-w64-mingw32-objdump -p "$f" | sed -n "s/.*DLL Name: //p"); do
            if [ -f "$root/bin/$dll" ] && [ ! -f "$bin/$dll" ]; then
                cp "$root/bin/$dll" "$bin/"
                next="$next $bin/$dll"
            fi
        done
    done
    todo=$next
done

# Licences and sources: one row per DLL; libslirp from its source release.
lic=$out/licenses
rm -rf "$lic" "$d/qemu-win-sources" && mkdir -p "$lic" "$d/qemu-win-sources"
printf "| DLL | Package | Version | Licence |\n|---|---|---|---|\n" >"$lic/libraries.md"
packages=
for f in $(cd "$bin" && ls *.dll | LC_ALL=C sort); do
    if pkg=$(rpm -qf "$root/bin/$f" --qf "%{NAME}\n" 2>/dev/null) && [ "$pkg" != "${pkg#mingw}" ]; then
        rpm -q "$pkg" --qf "| $f | %{NAME} | %{VERSION}-%{RELEASE} | %{LICENSE} |\n" >>"$lic/libraries.md"
        mkdir -p "$lic/$pkg"
        for l in $(rpm -qL "$pkg"); do cp "$l" "$lic/$pkg/"; done
        packages="$packages $(rpm -q "$pkg" --qf "%{SOURCERPM}\n")"
    else
        case $f in
            libslirp-0.dll)
                printf "| %s | libslirp | 4.8.0 (own build) | BSD-3-Clause |\n" "$f" >>"$lic/libraries.md"
                mkdir -p "$lic/libslirp" && cp /tmp/slirp/COPYRIGHT "$lic/libslirp/" ;;
            *) echo "error FETCH005: no package found for $f" >&2; exit 1 ;;
        esac
    fi
done
cp "$d/qemu-win-src/COPYING" "$lic/QEMU-COPYING.txt"
cp "$d/qemu-win-src/COPYING.LIB" "$lic/QEMU-COPYING.LIB.txt"
cp "$d/libslirp-4.8.0.tar.gz" "$d/qemu-win-sources/"
(cd "$d/qemu-win-sources" && dnf -q download --source $(printf "%s\n" $packages | sort -u | sed "s/\.src\.rpm$//")) \
    || { echo "error FETCH005: cannot download the source packages of the DLLs" >&2; exit 1; }
chown -R "$HOST_IDS" downloads
' || fail "FETCH005: Windows QEMU build failed (container output above)"

[ -f "$d/qemu-win/bin/qemu-system-xtensa.exe" ] && [ -f "$d/qemu-win/licenses/libraries.md" ] \
    || fail "FETCH005: no Windows QEMU in $d/qemu-win"
printf 'build-qemu-windows: %s/qemu-win/bin/qemu-system-xtensa.exe built\n' "$d"
