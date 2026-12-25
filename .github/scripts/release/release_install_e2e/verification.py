"""Installation, CLI and state assertions used by native scenarios."""

import hashlib
import json
import subprocess
import re
import string
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from zipfile import ZipFile

from host_simulation.cli import typed_value
from host_simulation.installed_entry import STATE_KEYS, physical, read_installed_entry
from installer_contract import verify_contract_entries
from release_package_integrity import path_hash, verify_open_zip


def assert_success(result):
    code, stdout, stderr = result
    if code:
        raise AssertionError(f"installer failed ({code}): stdout={stdout!r}, stderr={stderr!r}")


def assert_failed(result, expected=None):
    if result[0] == 0 or (expected is not None and result[0] != expected):
        raise AssertionError(f"expected installer failure {expected}: {result!r}")


def assert_no_target(result, home, target):
    assert_failed(result)
    if target.exists() or any((home / name).exists() for name in (".agents", ".codex", ".claude")):
        raise AssertionError(f"rejected package changed the target: {result!r}")


def assert_rendered_global(template, installed, response_language):
    marker = b"{{RESPONSE_LANGUAGE}}"
    data = template.splitlines(keepends=True)
    indices = [i for i, line in enumerate(data) if line.rstrip(b"\r\n") == marker]
    if len(indices) != 1:
        raise AssertionError("expected one Global template data line")
    index = indices[0]
    literal = "".join("\\" + char if char in string.punctuation else char for char in response_language)
    data[index] = literal.encode("utf-8") + data[index][len(marker):]
    if installed != b"".join(data):
        raise AssertionError("installed Global Instructions differ from expected rendering")


SKILL_ROOTS = ("work", "tooling", "shared")
ENTRY_TEMPLATES = {PurePosixPath(name, "SKILL.md") for name in ("work", "tooling")}


@dataclass(frozen=True)
class SkillTree:
    directories: frozenset
    files: frozenset
    templates: frozenset


def expected_skill_tree(skills, verified_entries=None):
    """Capture files and physical directories from the entry's own source tree."""
    directories = set()
    files, templates = {}, {}
    for name in SKILL_ROOTS:
        root = skills / name
        if not physical(root, directory=True):
            raise AssertionError(f"unsafe Skill source directory: {root}")
        for path in (root, *root.rglob("*")):
            relative = PurePosixPath(path.relative_to(skills).as_posix())
            if physical(path, directory=True):
                directories.add(relative)
            elif physical(path):
                if relative in ENTRY_TEMPLATES:
                    content = path.read_bytes()
                    templates[relative] = content
                    files[relative] = hashlib.sha256(content).hexdigest()
                elif verified_entries is None:
                    files[relative] = path_hash(path)
                else:
                    files[relative] = verified_entries[f"skills/{relative}"]
            else:
                raise AssertionError(f"unsafe Skill source resource: {path}")
    return skill_expectation(directories, files, templates)


def assert_package_skill_tree(expected, packaged, verified_entries=None):
    """Compare actual extracted resources against the independent checkout tree."""
    actual = expected_skill_tree(packaged, verified_entries)
    if (actual.directories, actual.files) != (expected.directories, expected.files):
        raise AssertionError("packaged Skills differ from repository resources")
    for path, _, _ in sorted(actual.templates - expected.templates):
        raise AssertionError(f"packaged Skill entry template differs: {path}")
    if {path.name for path in packaged.iterdir()} != set(SKILL_ROOTS):
        raise AssertionError("unexpected packaged Skill roots")
    return expected


def expected_zip_skills(archive, source_contract=None):
    """Use the verified transfer archive's members without extracting it again."""
    directories = set()
    files, templates = {}, {}
    with ZipFile(archive) as package:
        entries = verify_open_zip(package)
        if source_contract is not None:
            verify_contract_entries(entries, source_contract)
        for member in package.infolist():
            path = PurePosixPath(member.filename)
            if len(path.parts) < 2 or path.parts[0] != "skills" or path.parts[1] not in SKILL_ROOTS:
                continue
            relative = PurePosixPath(*path.parts[1:])
            directories.update(parent for parent in relative.parents if parent.parts)
            if member.is_dir():
                directories.add(relative)
            else:
                files[relative] = entries[member.filename]
                if relative in ENTRY_TEMPLATES:
                    templates[relative] = package.read(member)
    return skill_expectation(directories, files, templates)


def skill_expectation(directories, files, templates):
    if not ENTRY_TEMPLATES <= files.keys() or PurePosixPath("shared/SKILL.md") in files:
        raise AssertionError("invalid source Skill entry templates or Shared role")
    return SkillTree(frozenset(directories),
                     frozenset((path, digest) for path, digest in files.items() if path not in ENTRY_TEMPLATES),
                     frozenset((path, content, files[path]) for path, content in templates.items()))


def assert_cli_help(*binaries):
    for binary in binaries:
        subprocess.run([str(binary), "--help"], check=True, capture_output=True, timeout=30)


def assert_installation(layout, info, expected_skills, global_instructions, response_language="auto", retained_global=None, *, observation=None):
    """Exact State, source-derived resources and physical discovery entries."""
    if observation is None:
        observation = layout.observe()
    observed = {Path(path): value for path, value in observation.entries.items()}
    if layout.state not in observation.contents:
        raise AssertionError("missing or unsafe State")
    raw_state = observation.contents[layout.state].decode("utf-8")
    state = json.loads(raw_state)
    if set(state) != set(STATE_KEYS):
        raise AssertionError(f"unexpected installation state fields: {sorted(state)!r}")
    expected_state = {
        "host": layout.host,
        "version": info["version"],
        "rust_workspace_version": info["rust_workspace_version"],
        "status": "installed",
        "response_language": response_language,
        "base_dir": layout.base_dir,
        "global_instructions_dir": layout.global_dir if global_instructions else None,
    }
    for field, expected in expected_state.items():
        actual = state[field]
        if isinstance(expected, Path) and isinstance(actual, str):
            actual = Path(actual)
        if actual != expected:
            raise AssertionError(f"unexpected installation state {field}: expected {expected!r}, got {state[field]!r}")
    if {path.name for path in observed if path.parent == layout.install} != {"skills", "bin", "install-state.json"}:
        raise AssertionError("unexpected installation root entries")
    if not all(observed.get(path) == "directory" for path in (layout.install, layout.skills, layout.work.parent)):
        raise AssertionError("unsafe installation resource directory")
    entries = {name: read_installed_entry(layout.discovery, name) for name in ("work", "tooling")}
    for paths in entries.values():
        if paths["state"] != layout.state:
            raise AssertionError("entry belongs to another installation")
    manifest = []
    skill_dirs, skill_files = set(), set()
    for part in ("skills", "bin"):
        parent = layout.install / part
        for path, value in observed.items():
            if path == parent or not path.is_relative_to(parent):
                continue
            relative = path.relative_to(parent)
            skill_path = PurePosixPath(relative.as_posix())
            if value == "unsafe entry":
                raise AssertionError(f"unsafe managed resource: {path}")
            if value == "directory":
                if part == "skills":
                    skill_dirs.add(skill_path)
            else:
                manifest.append({"path": f"{part}/{relative.as_posix()}", "sha256": value})
                if part == "skills":
                    skill_files.add((skill_path, value))
    if (skill_dirs, skill_files) != (expected_skills.directories, expected_skills.files):
        raise AssertionError("installed Skills differ from source resources")
    for name in ("work", "tooling"):
        path = layout.discovery / name / "SKILL.md"
        manifest.append({"path": f"host-skills/{name}/SKILL.md", "sha256": observed[path]})
    if global_instructions:
        if layout.global_file not in observation.contents:
            raise AssertionError("missing or unsafe Global Instructions")
        manifest.append({"path": f"global/{layout.global_file.name}", "sha256": observed[layout.global_file]})
    if state["files"] != sorted(manifest, key=lambda file: file["path"]):
        raise AssertionError("State Manifest differs from installed resources")
    # Normalize equivalent JSON string escapes only; whitespace, key order, LF and EOF remain observable.
    normalized = re.sub(r'"(?:[^"\\]|\\.)*"', lambda token: json.dumps(json.loads(token.group()), ensure_ascii=False), raw_state)
    if (tuple(state) != STATE_KEYS or
            any(list(file) != ["path", "sha256"] for file in state["files"]) or
            normalized != json.dumps(state, ensure_ascii=False, indent=2) + "\n"):
        raise AssertionError("State JSON serialization is not canonical Pretty JSON")
    if {path.name for path in observed if path.parent == layout.work.parent} != {layout.work.name, layout.skill.name}:
        raise AssertionError("CLI directory must hold exactly Work and Skill binaries")
    if layout.has_pending_transaction():
        raise AssertionError("a successful installation retained its transaction")
    if retained_global is not None:
        if global_instructions or observation.contents.get(layout.global_file) != retained_global:
            raise AssertionError("unmanaged Global Instructions changed")
    elif global_instructions != (layout.global_file in observation.contents):
        raise AssertionError("Global Instructions presence does not match the selection")
    if observed.get(layout.global_file) == "unsafe entry" or observed.get(layout.global_dir) == "unsafe entry":
        raise AssertionError("unsafe Global Instructions path")
    return entries


def assert_installed_resolution(entries, home):
    """Both Skills resolve the same Shared tree and CLI independently of Global Instructions."""
    assert_validated_root(entries["work"], home)
    for name, paths in entries.items():
        result = subprocess.run([str(paths["skill"]), "discover", "--install", str(paths["install"]), "--skill", name],
                                cwd=home, capture_output=True, timeout=60, check=True)
        if not typed_value(json.loads(result.stdout), "data", "skill-discover-response")["children"]:
            raise AssertionError(f"{name} has no discoverable instructions")
        subprocess.run([str(paths["skill"]), "resolve", "--install", str(paths["install"]), "--request", "-"],
                       input=json.dumps({"schema": "skill-resolve-request", "selections": [{"skill": name}]}).encode(),
                       cwd=home, capture_output=True, timeout=60, check=True)


def assert_validated_root(paths, cwd):
    result = subprocess.run([str(paths["skill"]), "validate", "--install", str(paths["install"])],
                            cwd=cwd, capture_output=True, timeout=60, check=True)
    body = json.loads(result.stdout)
    validated = typed_value(body, "data", "skill-validate-response")
    checked = validated["checked"]
    if not validated["valid"] or sum(item == "shared:bootstrap.md" for item in checked) != 1:
        raise AssertionError(f"installed Skills failed validation: {body!r}")
