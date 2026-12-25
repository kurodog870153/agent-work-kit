"""Installer CLI behavior and first installation against the formal package."""

import csv
import json
import os
import subprocess
import sys

from host_simulation.installed_entry import read_installed_entry

from ..layout import HostLayout
from ..process import run_installer_for_host
from ..verification import assert_failed, assert_installation, assert_no_target, assert_success, assert_validated_root


def exercise_cli_entries(package, source, options_path, root, run_installer):
    with options_path.open(encoding="utf-8", newline="") as stream:
        options = [row["name"].encode("ascii") for row in csv.DictReader(stream, delimiter="\t")
                   if row["kind"] == "option" and row["name"].startswith("--")]
    if not options:
        raise AssertionError("installer options manifest is empty")
    for entry, option in ((package, "-h"), (source, "--help")):
        help_home = root / f"help {entry.name}"
        help_home.mkdir()
        result = run_installer(entry, help_home, [option])
        assert_success(result)
        if not all(flag in result[1] for flag in options):
            raise AssertionError(f"{entry.name} {option} omitted a CLI option: {result!r}")
        dry = run_installer(entry, help_home, ["--non-interactive", "--global-instructions", "no", "--dry-run"])
        assert_success(dry)
        if b"Dry run:" not in dry[1] or b"version" not in dry[1].lower():
            raise AssertionError(f"{entry.name} dry run omitted its summary: {dry!r}")
        verbose = run_installer(entry, help_home, ["--non-interactive", "--global-instructions", "no", "--dry-run", "--verbose"])
        assert_success(verbose)
        if b"Installer" not in verbose[1]:
            raise AssertionError(f"{entry.name} verbose dry run omitted diagnostics: {verbose!r}")
        rejected = run_installer(entry, help_home, ["--unknown"])
        assert_failed(rejected, 2)
        if b"--unknown" not in rejected[2]:
            raise AssertionError(f"{entry.name} omitted its unknown option diagnostic: {rejected!r}")
        if any((help_home / name).exists() for name in (".agents", ".codex", ".claude")):
            raise AssertionError("read-only CLI actions wrote installation data")


def install_package(script, root, host, platform, info, expected_skills, common, run_installer):
    mismatch = root / "wrong Host selection"
    mismatch.mkdir()
    wrong = HostLayout(mismatch, "claude" if host == "codex" else "codex", platform)
    assert_no_target(run_installer_for_host(script, mismatch, common, host=wrong.host), mismatch, wrong.skills)

    home = root / "first install"
    home.mkdir()
    layout = HostLayout(home, host, platform)
    # Third-party Skill symlinks remain outside our managed source boundary.
    foreign = root / "unrelated-skill"
    foreign.mkdir(exist_ok=True)
    layout.discovery.mkdir(parents=True, exist_ok=True)
    foreign_link = layout.discovery / "find-skills"
    if sys.platform == "win32":
        subprocess.run(["cmd.exe", "/D", "/C", "mklink", "/J", str(foreign_link), str(foreign)],
                       check=True, capture_output=True, timeout=30)
    else:
        os.symlink(foreign, foreign_link, target_is_directory=True)
    assert_success(run_installer(script, home, common))
    entries = assert_installation(layout, info, expected_skills, global_instructions=False)
    if foreign_link.resolve() != foreign.resolve():
        raise AssertionError("installer modified unrelated Skill")
    assert_validated_root(entries["work"], layout.home)
    # Tampered entry paths must fail closed, even when correct binaries still exist.
    entry = layout.discovery / "work/SKILL.md"
    original = entry.read_bytes()
    try:
        lines = original.decode("utf-8").splitlines()
        entry.write_text("\n".join(line if not line.startswith("- Skill CLI: ")
                                   else "- Skill CLI: " + json.dumps(str(home / "missing-cli"))
                                   for line in lines) + "\n", encoding="utf-8")
        try:
            read_installed_entry(layout.discovery, "work")
        except AssertionError:
            pass
        else:
            raise AssertionError("tampered entry path was accepted")
        assert_success(run_installer(script, home, common))
        repaired = layout.observe()
        assert_installation(layout, info, expected_skills, global_instructions=False, observation=repaired)
        if entry.read_bytes() != original:
            raise AssertionError("reinstallation did not repair the tampered entry")
    except BaseException:
        entry.write_bytes(original)
        raise
    assert_success(run_installer(script, home, [*common, "--base-dir", str(home)]))
    observed = layout.observe()
    assert_installation(layout, info, expected_skills, global_instructions=False, observation=observed)
    if observed.entries != repaired.entries:
        raise AssertionError("reinstalling changed the installed resources")
    return layout
