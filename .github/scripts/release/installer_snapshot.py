"""Observe exact installer test resources without invoking the installer verifier."""

import argparse
import base64
import hashlib
import os
import stat
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from release_package_integrity import path_hash
from operation_timing import accumulate


class Snapshot:
    def __init__(self, keep_bytes=(), reject_unsafe=False, *, deferred_hashes=None):
        self.entries = {}
        self.contents = {}
        self.keep_bytes = keep_bytes
        self.reject_unsafe = reject_unsafe
        self.deferred_hashes = deferred_hashes

    def capture(self, path, expect_directory=None, required=False, *, info=None):
        if info is None:
            try:
                info = path.lstat()
            except FileNotFoundError:
                if required:
                    raise
                return
        mode = info.st_mode
        unsafe = stat.S_ISLNK(mode) or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        if not unsafe and stat.S_ISDIR(mode) and expect_directory is not False:
            self.entries[str(path)] = "directory"
            with os.scandir(path) as children:
                for child in children:
                    self.capture(Path(child.path), info=child.stat(follow_symlinks=False))
        elif not unsafe and stat.S_ISREG(mode) and expect_directory is not True:
            if path in self.keep_bytes:
                with accumulate("snapshot-file-read-and-hash"):
                    content = path.read_bytes()
                    self.contents[path] = content
                    self.entries[str(path)] = hashlib.sha256(content).hexdigest()
            elif self.deferred_hashes is not None:
                self.deferred_hashes.append(path)
            else:
                with accumulate("snapshot-file-read-and-hash"):
                    self.entries[str(path)] = path_hash(path)
        elif self.reject_unsafe or required and expect_directory is True:
            raise ValueError(f"unsafe snapshot entry: {path}")
        else:
            self.entries[str(path)] = "unsafe entry"


def native_snapshot(base, windows):
    files = []
    snapshot = Snapshot(reject_unsafe=windows, deferred_hashes=files)
    if not windows:
        for name in ("t", "home"):
            path = base / name
            if path.is_symlink() or not path.is_dir() or not os.access(path, os.R_OK | os.X_OK):
                raise ValueError(f"snapshot required directory is missing or inaccessible: {path}")
        global_dir = base / "g"
        if os.path.lexists(global_dir) and (
            global_dir.is_symlink() or not global_dir.is_dir() or not os.access(global_dir, os.R_OK | os.X_OK)
        ):
            raise ValueError(f"snapshot optional directory is unsafe or inaccessible: {global_dir}")
    snapshot.capture(base / "t", expect_directory=True, required=not windows)
    global_dir = base / "g"
    snapshot.capture(global_dir, expect_directory=True, required=not windows and os.path.lexists(global_dir))
    with ThreadPoolExecutor(max_workers=2) as executor:
        for path, digest in zip(files, executor.map(path_hash, files), strict=True):
            snapshot.entries[str(path)] = digest
    for name, value in sorted(snapshot.entries.items()):
        relative = str(Path(name).relative_to(base))
        if windows:
            relative = os.sep + relative
        if value == "directory":
            yield f"directory {relative}"
        elif value == "unsafe entry":
            yield f"unsafe {relative}"
        elif windows:
            yield f"{relative}  {value}"
        else:
            yield f"{value}  {relative}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("macos", "windows"))
    parser.add_argument("base", type=Path)
    parser.add_argument("--stream", action="store_true", help="Return a fresh UTF-8 snapshot framed as one ASCII line")
    args = parser.parse_args()
    windows = args.platform == "windows"
    if args.stream:
        # Windows PowerShell may prepend a UTF-8 BOM to the first pipe write.
        sys.stdin.reconfigure(encoding="utf-8-sig")
        for request in sys.stdin:
            if request.rstrip("\r\n") != "snapshot":
                raise ValueError("unknown snapshot request")
            data = "\n".join(native_snapshot(args.base, windows)).encode("utf-8")
            print(base64.b64encode(data).decode("ascii"), flush=True)
    else:
        for record in native_snapshot(args.base, windows):
            print(record)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(f"Snapshot failed: {error}") from error
