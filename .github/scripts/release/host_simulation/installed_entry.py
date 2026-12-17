"""Validate physical Host entries and their same-install paths."""

import hashlib
import json
import os
import stat
import sys
from pathlib import Path

from .cli import check


STATE_KEYS = ("host", "version", "rust_workspace_version", "base_dir",
              "global_instructions_dir", "response_language", "status", "files")


def valid_response_language(value):
    if not isinstance(value, str) or not value or value != value.strip(
            "\x20\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u202f\u205f\u3000"):
        return False
    if value.isascii() and value.lower() == "auto" and value != "auto":
        return False
    if any(ord(char) <= 31 or 127 <= ord(char) <= 159 or char in "\u2028\u2029" for char in value):
        return False
    try:
        return len(value.encode("utf-8")) <= 256
    except UnicodeEncodeError:
        return False


def unique_json_object(pairs):
    result = dict(pairs)
    check(len(result) == len(pairs), "duplicate installation State field")
    return result


def derive_install_dir(base_dir, host):
    """Derive the managed root from the State identity."""
    host_dir = {"codex": ".agents", "claude": ".claude"}[host]
    return base_dir / host_dir / "agent-work-kit"


def physical(path, directory=False):
    """Check physical files/directories without following a reparse point."""
    try:
        info = path.lstat()
    except OSError:
        return False
    return (not stat.S_ISLNK(info.st_mode)
            and not (getattr(info, "st_file_attributes", 0) & 0x400)
            and (stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode)))


def read_installed_entry(discovery, name):
    """Read actual entry paths; no alternate CLI or install root is supplied."""
    discovery = Path(discovery)
    check(all(physical(path, directory=True) for path in (discovery.parent, discovery)),
          f"invalid physical discovery directory: {discovery}")
    directory = discovery / name
    entry = directory / "SKILL.md"
    check(physical(directory, directory=True) and physical(entry), f"invalid physical entry: {entry}")
    check({p.name for p in directory.iterdir()} == {"SKILL.md"}, f"unexpected entry contents: {directory}")
    text = entry.read_text(encoding="utf-8")
    lines = text.splitlines()
    check(lines and lines[0] == "---" and f"name: {name}" in lines[1:4], f"invalid entry Frontmatter: {entry}")
    labels = {"Shared Bootstrap": "bootstrap", "Skill Root": "root", "Skill CLI": "skill",
              "Skill CLI --install": "install", "Installation State": "state"}
    if name == "work":
        labels["Work CLI"] = "work"
    paths = {}
    for line in lines:
        if not line.startswith("- "):
            continue
        label, separator, encoded = line[2:].partition(": ")
        if label not in labels:
            check(label != "Work CLI", "Tooling entry must not depend on Work CLI")
            continue
        key = labels[label]
        check(separator and key not in paths, f"invalid or duplicate entry path: {label}")
        value = json.loads(encoded)
        check(isinstance(value, str), f"entry path is not a string: {label}")
        path = Path(value)
        check(path.is_absolute(), f"entry path is not absolute: {label}")
        paths[key] = path
    check(set(paths) == set(labels.values()), f"missing entry paths: {entry}")
    check(physical(paths["state"]), "missing or unsafe State")
    state = json.loads(paths["state"].read_text(encoding="utf-8"), object_pairs_hook=unique_json_object)
    check(isinstance(state, dict) and set(state) == set(STATE_KEYS), "invalid installation State fields")
    check(valid_response_language(state["response_language"]), "invalid installation State response language")
    expected_host = {".agents": "codex", ".claude": "claude"}.get(discovery.parent.name)
    check(expected_host is not None and state["host"] == expected_host and state["status"] == "installed",
          "invalid installation State or Host")
    check(isinstance(state["base_dir"], str), "invalid installation Base directory")
    base_dir = Path(state["base_dir"])
    check(base_dir.is_absolute() and base_dir == base_dir.resolve(), "invalid installation Base directory")
    base = derive_install_dir(base_dir, expected_host)
    check(discovery == base.parent / "skills", "discovery directory does not match installation State")
    suffix = ".exe" if sys.platform == "win32" else ""
    expected = {"bootstrap": base / "skills/shared/bootstrap.md",
                "root": base / "skills" / name / "instructions/instructions.md",
                "skill": base / "bin" / f"skill{suffix}",
                "install": base / "skills", "state": base / "install-state.json"}
    if name == "work":
        expected["work"] = base / "bin" / f"work{suffix}"
    check(paths == expected and all(physical(path, directory=True) for path in (base_dir, base.parent, base)),
          "entry paths do not belong to the same installation")
    for parent in (base.parent, base):
        check(not os.path.lexists(parent / ".agent-work-kit-txn"), "installation has a pending transaction")
    for key, path in paths.items():
        check(physical(path, directory=key == "install"), f"missing or unsafe {key}: {path}")
        for parent in path.parents:
            if parent == base:
                break
            check(physical(parent, directory=True), f"unsafe entry path component: {parent}")
    for relative, path in ((f"host-skills/{name}/SKILL.md", entry),
                           ("skills/shared/bootstrap.md", paths["bootstrap"]),
                           (f"skills/{name}/instructions/instructions.md", paths["root"])):
        content = path.read_bytes()
        check(content.strip(), f"empty installed document: {relative}")
        digest = hashlib.sha256(content).hexdigest()
        check(state["files"].count({"path": relative, "sha256": digest}) == 1,
              f"installed document differs from State Manifest: {relative}")
    return paths
