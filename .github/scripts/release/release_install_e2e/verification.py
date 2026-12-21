"""Installation, CLI and state assertions used by native scenarios."""

import hashlib
import json
import subprocess
import re
import string
from pathlib import Path, PurePosixPath
from zipfile import ZipFile

from host_simulation.cli import typed_value
from host_simulation.installed_entry import STATE_KEYS, physical, read_installed_entry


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


def expected_skill_tree(skills):
    """Capture files and physical directories from the entry's own source tree."""
    directories = set()
    files = {}
    for name in SKILL_ROOTS:
        root = skills / name
        if not physical(root, directory=True):
            raise AssertionError(f"unsafe Skill source directory: {root}")
        for path in (root, *root.rglob("*")):
            relative = PurePosixPath(path.relative_to(skills).as_posix())
            if physical(path, directory=True):
                directories.add(relative)
            elif physical(path):
                files[relative] = hashlib.sha256(path.read_bytes()).hexdigest()
            else:
                raise AssertionError(f"unsafe Skill source resource: {path}")
    return skill_expectation(directories, files)


def assert_package_skill_tree(source, packaged):
    """Compare actual extracted resources against the independent checkout tree."""
    expected = expected_skill_tree(source)
    actual = expected_skill_tree(packaged)
    if actual != expected:
        raise AssertionError("packaged Skills differ from repository resources")
    for relative in ENTRY_TEMPLATES:
        if (source / relative).read_bytes() != (packaged / relative).read_bytes():
            raise AssertionError(f"packaged Skill entry template differs: {relative}")
    if {path.name for path in packaged.iterdir()} != set(SKILL_ROOTS):
        raise AssertionError("unexpected packaged Skill roots")
    return expected


def expected_zip_skills(archive):
    """Use the verified transfer archive's members without extracting it again."""
    directories = set()
    files = {}
    with ZipFile(archive) as package:
        for member in package.infolist():
            path = PurePosixPath(member.filename)
            if len(path.parts) < 2 or path.parts[0] != "skills" or path.parts[1] not in SKILL_ROOTS:
                continue
            relative = PurePosixPath(*path.parts[1:])
            directories.update(parent for parent in relative.parents if parent.parts)
            if member.is_dir():
                directories.add(relative)
            else:
                files[relative] = hashlib.sha256(package.read(member)).hexdigest()
    return skill_expectation(directories, files)


def skill_expectation(directories, files):
    if not ENTRY_TEMPLATES <= files.keys() or PurePosixPath("shared/SKILL.md") in files:
        raise AssertionError("invalid source Skill entry templates or Shared role")
    return frozenset(directories), frozenset(
        (path, digest) for path, digest in files.items() if path not in ENTRY_TEMPLATES
    )


def assert_cli_help(*binaries):
    for binary in binaries:
        subprocess.run([str(binary), "--help"], check=True, capture_output=True, timeout=30)


def assert_installation(layout, info, expected_skills, global_instructions, response_language="auto", retained_global=None):
    """Exact State, source-derived resources and physical discovery entries."""
    raw_state = layout.state.read_bytes().decode("utf-8")
    state = json.loads(raw_state)
    if (set(state) != set(STATE_KEYS) or state["host"] != layout.host or state["version"] != info["version"] or
            state["rust_workspace_version"] != info["rust_workspace_version"] or state["status"] != "installed" or
            state["response_language"] != response_language or
            Path(state["base_dir"]) != layout.base_dir or
            state["global_instructions_dir"] != (str(layout.global_dir) if global_instructions else None)):
        raise AssertionError(f"unexpected installation state: {state!r}")
    if {p.name for p in layout.install.iterdir()} != {"skills", "bin", "install-state.json"}:
        raise AssertionError("unexpected installation root entries")
    if not all(physical(path, directory=True) for path in (layout.install, layout.skills, layout.work.parent)):
        raise AssertionError("unsafe installation resource directory")
    entries = {name: read_installed_entry(layout.discovery, name) for name in ("work", "tooling")}
    for paths in entries.values():
        if paths["state"] != layout.state:
            raise AssertionError("entry belongs to another installation")
    manifest = []
    skill_dirs, skill_files = set(), set()
    for part in ("skills", "bin"):
        for path in (layout.install / part).rglob("*"):
            relative = path.relative_to(layout.install / part)
            skill_path = PurePosixPath(relative.as_posix())
            if physical(path):
                digest = hashlib.sha256(path.read_bytes()).hexdigest()
                manifest.append({"path": f"{part}/{relative.as_posix()}", "sha256": digest})
                if part == "skills":
                    skill_files.add((skill_path, digest))
            elif physical(path, directory=True):
                if part == "skills":
                    skill_dirs.add(skill_path)
            else:
                raise AssertionError(f"unsafe managed resource: {path}")
    if (skill_dirs, skill_files) != expected_skills:
        raise AssertionError("installed Skills differ from source resources")
    for name in ("work", "tooling"):
        path = layout.discovery / name / "SKILL.md"
        manifest.append({"path": f"host-skills/{name}/SKILL.md", "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
    if global_instructions:
        manifest.append({"path": f"global/{layout.global_file.name}", "sha256": hashlib.sha256(layout.global_file.read_bytes()).hexdigest()})
    if state["files"] != sorted(manifest, key=lambda file: file["path"]):
        raise AssertionError("State Manifest differs from installed resources")
    # Normalize equivalent JSON string escapes only; whitespace, key order, LF and EOF remain observable.
    normalized = re.sub(r'"(?:[^"\\]|\\.)*"', lambda token: json.dumps(json.loads(token.group()), ensure_ascii=False), raw_state)
    if (tuple(state) != STATE_KEYS or
            any(list(file) != ["path", "sha256"] for file in state["files"]) or
            normalized != json.dumps(state, ensure_ascii=False, indent=2) + "\n"):
        raise AssertionError("State JSON serialization is not canonical Pretty JSON")
    if {p.name for p in layout.work.parent.iterdir()} != {layout.work.name, layout.skill.name}:
        raise AssertionError("CLI directory must hold exactly Work and Skill binaries")
    if layout.has_pending_transaction():
        raise AssertionError("a successful installation retained its transaction")
    if retained_global is not None:
        if global_instructions or layout.global_file.read_bytes() != retained_global:
            raise AssertionError("unmanaged Global Instructions changed")
    elif global_instructions != layout.global_file.is_file():
        raise AssertionError("Global Instructions presence does not match the selection")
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
