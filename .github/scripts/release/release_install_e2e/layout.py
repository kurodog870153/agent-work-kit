"""Installed filesystem layout and exact resource snapshots."""

import hashlib
import os

from host_simulation.installed_entry import derive_install_dir, physical


class HostLayout:
    """Independent managed root and Host-specific discovery parent."""

    def __init__(self, home, host, platform, base_dir=None):
        suffix = ".exe" if platform == "windows-x64-msvc" else ""
        self.host = host
        self.home = home
        self.base_dir = home if base_dir is None else base_dir
        self.install = derive_install_dir(self.base_dir, host)
        self.discovery = self.install.parent / "skills"
        self.skills = self.install / "skills"
        self.global_dir = home / (".codex" if host == "codex" else ".claude")
        self.global_file = self.global_dir / ("AGENTS.md" if host == "codex" else "CLAUDE.md")
        self.state = self.install / "install-state.json"
        self.work = self.install / "bin" / f"work{suffix}"
        self.skill = self.install / "bin" / f"skill{suffix}"

    def snapshot(self):
        files = {}
        if self.install.exists():
            files.update({str(p): hashlib.sha256(p.read_bytes()).hexdigest()
                          for p in self.install.rglob("*") if p.is_file()})
        for name in ("work", "tooling"):
            directory = self.discovery / name
            if physical(directory, directory=True):
                files.update({str(p): hashlib.sha256(p.read_bytes()).hexdigest()
                              for p in directory.rglob("*") if physical(p)})
            elif os.path.lexists(directory):
                files[str(directory)] = "unsafe entry"
        if self.global_file.is_file():
            files[str(self.global_file)] = hashlib.sha256(self.global_file.read_bytes()).hexdigest()
        return files
