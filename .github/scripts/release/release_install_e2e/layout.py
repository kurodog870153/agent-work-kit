"""Installed filesystem layout and exact resource snapshots."""

import hashlib
import os
import stat

from host_simulation.installed_entry import derive_install_dir, physical


class HostLayout:
    """Independent managed root and Host-specific discovery parent."""

    def __init__(self, home, host, platform, base_dir=None):
        suffix = ".exe" if platform == "windows-x64-msvc" else ""
        self.host = host
        self.home = home
        self.base_dir = home if base_dir is None else base_dir
        self.install = derive_install_dir(self.base_dir, host)
        self.transaction = self.install.parent / ".agent-work-kit-txn"
        self.legacy_transaction = self.install / ".agent-work-kit-txn"
        self.discovery = self.install.parent / "skills"
        self.skills = self.install / "skills"
        self.global_dir = home / (".codex" if host == "codex" else ".claude")
        self.global_file = self.global_dir / ("AGENTS.md" if host == "codex" else "CLAUDE.md")
        self.state = self.install / "install-state.json"
        self.work = self.install / "bin" / f"work{suffix}"
        self.skill = self.install / "bin" / f"skill{suffix}"

    def has_pending_transaction(self):
        return any(os.path.lexists(path) for path in (self.transaction, self.legacy_transaction))

    def snapshot(self):
        entries = {}

        def capture(path, expect_directory=None):
            try:
                info = path.lstat()
            except FileNotFoundError:
                return
            mode = info.st_mode
            if stat.S_ISLNK(mode) or (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
                entries[str(path)] = "unsafe entry"
            elif stat.S_ISDIR(mode) and expect_directory is not False:
                entries[str(path)] = "directory"
                for child in path.iterdir():
                    capture(child)
            elif stat.S_ISREG(mode) and expect_directory is not True:
                entries[str(path)] = hashlib.sha256(path.read_bytes()).hexdigest()
            else:
                entries[str(path)] = "unsafe entry"

        if physical(self.install.parent, directory=True):
            capture(self.install, expect_directory=True)
            if physical(self.discovery, directory=True):
                for name in ("work", "tooling"):
                    capture(self.discovery / name, expect_directory=True)
            elif os.path.lexists(self.discovery):
                entries[str(self.discovery)] = "unsafe entry"
        elif os.path.lexists(self.install.parent):
            entries[str(self.install.parent)] = "unsafe entry"
        if physical(self.global_dir, directory=True):
            capture(self.global_file, expect_directory=False)
        elif os.path.lexists(self.global_dir):
            entries[str(self.global_dir)] = "unsafe entry"
        return entries
