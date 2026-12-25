"""Installed filesystem layout and exact resource snapshots."""

import os

from host_simulation.installed_entry import (
    HOST_IDENTITY, JOURNAL, RESOURCE_PATHS, STATE_CONSTANTS, derive_install_dir, has_pending_transaction, physical,
)
from installer_snapshot import Snapshot
from operation_timing import accumulate


class HostLayout:
    """Independent managed root and Host-specific discovery parent."""

    def __init__(self, home, host, platform, base_dir=None):
        suffix = ".exe" if platform == "windows-x64-msvc" else ""
        self.host = host
        self.home = home
        self.base_dir = home if base_dir is None else base_dir
        self.install = derive_install_dir(self.base_dir, host)
        self.transaction = self.install.parent / JOURNAL["basename"]
        self.legacy_transaction = self.install / JOURNAL["basename"]
        self.discovery = self.install.parent / "skills"
        self.skills = self.install / "skills"
        self.global_dir = home / HOST_IDENTITY[host][1]
        self.global_file = self.global_dir / HOST_IDENTITY[host][2]
        self.state = self.install / STATE_CONSTANTS["state-file"]
        self.work = self.install / (RESOURCE_PATHS["work-cli"] + suffix)
        self.skill = self.install / (RESOURCE_PATHS["skill-cli"] + suffix)

    def has_pending_transaction(self):
        return has_pending_transaction(self.install)

    def snapshot(self):
        return self.observe().entries

    def observe(self):
        with accumulate("snapshot-including-hash"):
            return self._observe()

    def _observe(self):
        snapshot = Snapshot(keep_bytes=(self.state, self.global_file))
        capture = snapshot.capture
        entries = snapshot.entries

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
        return snapshot
