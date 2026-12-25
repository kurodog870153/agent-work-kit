"""Validate physical Host entries and their same-install paths."""

import hashlib
import json
import os
import stat
import sys
from pathlib import Path

from installer_contract import load_contract
from .cli import check


_contract = load_contract(Path(__file__).resolve().parents[4])
HOST_IDENTITY = {name: (root, parent, file) for name, root, parent, file in _contract["identity"]}
RESOURCE_PATHS = {name: path for name, _, _, _, path, _, _ in _contract["resources"]}
_fields = _contract["state"]
STATE_KEYS = tuple(key for kind, key, _ in _fields if kind == "root-field")
STATE_CONSTANTS = {key: value for kind, key, value in _fields if kind == "constant"}
JOURNAL = {name: value for kind, name, value, _ in _contract["transaction"] if kind == "journal"}


def language_characters(rule):
    return "".join(chr(point) for kind, first, last in _fields if kind == rule
                   for point in range(int(first, 16), int(last, 16) + 1))


_trim = language_characters("language-trim")
_reject = frozenset(language_characters("language-reject"))


def valid_response_language(value):
    if not isinstance(value, str) or not value or value != value.strip(_trim):
        return False
    default = STATE_CONSTANTS["language-default"]
    if value.isascii() and value.lower() == default and value != default:
        return False
    if any(char in _reject for char in value):
        return False
    try:
        return len(value.encode("utf-8")) <= int(STATE_CONSTANTS["language-max-utf8-bytes"])
    except UnicodeEncodeError:
        return False


def unique_json_object(pairs):
    result = dict(pairs)
    check(len(result) == len(pairs), "duplicate installation State field")
    return result


def derive_install_dir(base_dir, host):
    """Derive the managed root from the State identity."""
    host_dir = HOST_IDENTITY[host][0]
    return base_dir / host_dir / "agent-work-kit"


def has_pending_transaction(install):
    return any(os.path.lexists(root / JOURNAL["basename"]) for root in (install.parent, install))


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
    expected_host = {parts[0]: host for host, parts in HOST_IDENTITY.items()}.get(discovery.parent.name)
    check(expected_host is not None and state["host"] == expected_host and state["status"] == STATE_CONSTANTS["status"],
          "invalid installation State or Host")
    check(isinstance(state["base_dir"], str), "invalid installation Base directory")
    base_dir = Path(state["base_dir"])
    check(base_dir.is_absolute() and base_dir == base_dir.resolve(), "invalid installation Base directory")
    base = derive_install_dir(base_dir, expected_host)
    check(discovery == base.parent / "skills", "discovery directory does not match installation State")
    suffix = ".exe" if sys.platform == "win32" else ""
    expected = {"bootstrap": base / "skills/shared/bootstrap.md",
                "root": base / "skills" / name / "instructions/instructions.md",
                "skill": base / (RESOURCE_PATHS["skill-cli"] + suffix),
                "install": base / "skills", "state": base / STATE_CONSTANTS["state-file"]}
    if name == "work":
        expected["work"] = base / (RESOURCE_PATHS["work-cli"] + suffix)
    check(paths == expected and all(physical(path, directory=True) for path in (base_dir, base.parent, base)),
          "entry paths do not belong to the same installation")
    check(not has_pending_transaction(base), "installation has a pending transaction")
    for key, path in paths.items():
        check(physical(path, directory=key == "install"), f"missing or unsafe {key}: {path}")
        for parent in path.parents:
            if parent == base:
                break
            check(physical(parent, directory=True), f"unsafe entry path component: {parent}")
    for relative, path in ((RESOURCE_PATHS["host-" + name], entry),
                           ("skills/shared/bootstrap.md", paths["bootstrap"]),
                           (f"skills/{name}/instructions/instructions.md", paths["root"])):
        content = path.read_bytes()
        check(content.strip(), f"empty installed document: {relative}")
        digest = hashlib.sha256(content).hexdigest()
        check(state["files"].count({"path": relative, "sha256": digest}) == 1,
              f"installed document differs from State Manifest: {relative}")
    return paths
