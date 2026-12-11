# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright 2026 The MSpice Authors
#
# Helper of scripts/package.sh (emu#018 R1, R6). Run with python3 -I:
#   package_zip.py <folder> <zip> <epoch> [manifest <name> <version> <platform>]
# With "manifest", writes <folder>/manifest.json first: version, platform and
# SHA-256 and size of every other file (R6). Then zips <folder> (the folder
# name is the top entry). Same input gives the same bytes: sorted entries,
# time stamps from <epoch> (commit time), modes 755 or 644, no extra fields.
import hashlib
import json
import os
import stat
import sys
import time
import zipfile


def files_below(folder):
    """Relative paths of every file below `folder`, sorted, with / separators."""
    found = []
    for dirpath, dirnames, filenames in os.walk(folder):
        dirnames.sort()
        for name in filenames:
            path = os.path.join(dirpath, name)
            if os.path.islink(path) or not os.path.isfile(path):
                sys.exit(f"package: {path}: not a regular file")
            found.append(os.path.relpath(path, folder).replace(os.sep, "/"))
    return sorted(found)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def write_manifest(folder, name, version, platform):
    entries = [
        {
            "path": rel,
            "sha256": sha256(os.path.join(folder, rel)),
            "size": os.path.getsize(os.path.join(folder, rel)),
        }
        for rel in files_below(folder)
        if rel != "manifest.json"
    ]
    manifest = {"name": name, "version": version, "platform": platform, "files": entries}
    with open(os.path.join(folder, "manifest.json"), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(manifest, handle, indent=2)
        handle.write("\n")


def write_zip(folder, out, epoch):
    top = os.path.basename(os.path.normpath(folder))
    stamp = time.gmtime(max(epoch, 315532800))[:6]  # ZIP dates start in 1980
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for rel in files_below(folder):
            path = os.path.join(folder, rel)
            executable = os.stat(path).st_mode & stat.S_IXUSR
            info = zipfile.ZipInfo(f"{top}/{rel}", date_time=stamp)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3  # Unix: modes below are read by unzip
            info.external_attr = (stat.S_IFREG | (0o755 if executable else 0o644)) << 16
            with open(path, "rb") as handle:
                archive.writestr(info, handle.read(), compresslevel=9)


def main(args):
    if len(args) not in (3, 7) or (len(args) == 7 and args[3] != "manifest"):
        sys.exit("usage: package_zip.py <folder> <zip> <epoch> [manifest <name> <version> <platform>]")
    folder, out, epoch = args[0], args[1], int(args[2])
    if len(args) == 7:
        write_manifest(folder, args[4], args[5], args[6])
    write_zip(folder, out, epoch)


if __name__ == "__main__":
    main(sys.argv[1:])
