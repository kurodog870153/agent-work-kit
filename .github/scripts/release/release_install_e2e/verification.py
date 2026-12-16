"""Installation, CLI and state assertions used by native scenarios."""

import hashlib
import json
import subprocess
import re
import string
from pathlib import Path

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


def assert_installation(layout, info, global_instructions, response_language="auto", retained_global=None):
    """Exact State, resource set, physical discovery entries and runnable binaries."""
    raw_state = layout.state.read_bytes().decode("utf-8")
    state = json.loads(raw_state)
    if (set(state) != set(STATE_KEYS) or state["host"] != layout.host or state["version"] != info["version"] or
            state["rust_workspace_version"] != info["rust_workspace_version"] or state["status"] != "installed" or
            state["response_language"] != response_language or
            Path(state["base_dir"]) != layout.base_dir or
            state["global_instructions_dir"] != (str(layout.global_dir) if global_instructions else None)):
        raise AssertionError(f"unexpected installation state: {state!r}")
    for required in ("work/instructions/instructions.md", "tooling/instructions/instructions.md", "shared/bootstrap.md"):
        if not (layout.skills / required).is_file():
            raise AssertionError(f"installation omitted {required}")
    if {p.name for p in layout.skills.iterdir()} != {"work", "tooling", "shared"}:
        raise AssertionError("unexpected managed Skills entries")
    if {p.name for p in layout.install.iterdir()} != {"skills", "bin", "install-state.json"}:
        raise AssertionError("unexpected installation root entries (or README installed)")
    entries = {name: read_installed_entry(layout.discovery, name) for name in ("work", "tooling")}
    for paths in entries.values():
        if paths["state"] != layout.state:
            raise AssertionError("entry belongs to another installation")
    manifest = []
    for part in ("skills", "bin"):
        for path in (layout.install / part).rglob("*"):
            if physical(path):
                manifest.append({"path": path.relative_to(layout.install).as_posix(), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()})
            elif not physical(path, directory=True):
                raise AssertionError(f"unsafe managed resource: {path}")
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
    for obsolete in ("work/SKILL.md", "tooling/SKILL.md", "shared/SKILL.md", "work/scripts", "tooling/scripts", "contract"):
        if (layout.skills / obsolete).exists():
            raise AssertionError(f"obsolete resource installed: {obsolete}")
    if {p.name for p in (layout.install / "bin").iterdir()} != {layout.work.name, layout.skill.name}:
        raise AssertionError("CLI directory must hold exactly Work and Skill binaries")
    for binary in (layout.work, layout.skill):
        subprocess.run([str(binary), "--help"], check=True, capture_output=True, timeout=30)
    if any(layout.install.glob(".agent-work-kit-txn*")):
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
