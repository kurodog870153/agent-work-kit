"""Read the shared installer tables for packaging, CI readers and the Lean projection."""

import re
import hashlib
from pathlib import Path

SOURCE = Path("os-scripts/common/installer")
HEADERS = {
    "options": "kind name canonical arity value_kind",
    "identity": "host root_parent global_parent global_file",
    "resources": "component source_kind source_path scope relative_path manifest_kind participant",
    "state": "kind name value",
    "transaction": "kind name classification ordinal",
    "global-policy": "enabled interactive target action",
}


def read_table(directory, name, *, raw=None):
    path = directory / (name + ".tsv")
    if directory.is_symlink() or path.is_symlink() or not path.is_file():
        raise ValueError(f"Missing or unsafe installer contract: {path}")
    data = path.read_bytes()
    if raw is not None:
        raw[path.name] = data
    header = HEADERS[name].split()
    if not data.endswith(b"\n") or not data.isascii():
        raise ValueError(f"Invalid installer contract encoding or ending: {path}")
    lines = data.decode("ascii").split("\n")
    if lines.pop() or lines.pop(0).split("\t") != header:
        raise ValueError(f"Invalid installer contract header or ending: {path}")
    rows = [tuple(line.split("\t")) for line in lines]
    if any(len(row) != len(header) or any(not re.fullmatch(r"[A-Za-z0-9._/-]+", field)
           or {"", ".", ".."}.intersection(field.split("/")) for field in row) for row in rows):
        raise ValueError(f"Invalid installer contract fields: {path}")
    return rows


def require(condition, name):
    if not condition:
        raise ValueError(f"Invalid installer contract: {name}")


def validate_options(rows):
    dispatch = {"--help": "none", "-h": "none", "--host": "host", "--base-dir": "path",
                "--instructions-dir": "path", "--response-language": "language",
                "--global-instructions": "yes_no", "--non-interactive": "none",
                "--dry-run": "none", "--verbose": "none"}
    require([row[1] for row in rows] == list(dispatch), "options")
    for kind, name, canonical, arity, value in rows:
        require(kind == "option" and value == dispatch[name] and arity == str(int(value != "none"))
                and canonical == ("--help" if name == "-h" else name), "options")


def validate_identity(rows):
    require([row[0] for row in rows] == ["codex", "claude"], "identity")
    for host, root, parent, filename in rows:
        require(parent == "." + host and root == (".agents" if host == "codex" else parent)
                and filename == ("AGENTS.md" if host == "codex" else host.upper() + ".md"), "identity")


def validate_resources(rows):
    require([row[0] for row in rows] == ["work", "tooling", "shared", "work-cli", "skill-cli",
                                         "host-work", "host-tooling", "global"], "resources")
    for name, kind, source, scope, path, manifest, participant in rows:
        if name.startswith("host-"):
            skill = name[5:]
            require(kind == "entry_template" and scope == "host" and participant == name
                    and source == f"skills/{skill}/SKILL.md" and path == "host-" + source, "resources")
        elif name == "global":
            require(kind == "global_template" and source == "instructions/global-instructions.md"
                    and scope == path == participant == name, "resources")
        else:
            binary = name.endswith("-cli")
            require(scope == "install" and participant == "root" and path == source
                    and kind == ("binary" if binary else "skill_tree")
                    and path == ("bin/" + name[:-4] if binary else "skills/" + name), "resources")
        require(manifest == ("tree" if kind == "skill_tree" else "file"), "resources")


def validate_state(rows):
    fields = {"host": "host", "version": "version", "rust_workspace_version": "version",
              "base_dir": "absolute-path", "global_instructions_dir": "nullable-path",
              "response_language": "language", "status": "status", "files": "manifest"}
    require(rows[:8] == [("root-field", key, value) for key, value in fields.items()]
            and rows[8:10] == [("file-field", "path", "relative-path"), ("file-field", "sha256", "sha256")],
            "state fields")
    constants = rows[10:14]
    require([r[:2] for r in constants] == [("constant", key) for key in
            ("state-file", "status", "language-default", "language-max-utf8-bytes")], "state constants")
    require([row[2] for row in constants] == ["install-state.json", "installed", "auto", "256"], "state constants")
    # Check codepoint sets independently of how adjacent ranges are grouped.
    require([row[0] for row in rows[14:]] == ["language-trim"] * 7 + ["language-reject"] * 3, "language order")
    points = {"language-trim": [], "language-reject": []}
    for kind, first, last in rows[14:]:
        require(kind in points and re.fullmatch("[0-9A-F]{4}", first)
                and re.fullmatch("[0-9A-F]{4}", last) and first <= last, "language range")
        points[kind].extend(range(int(first, 16), int(last, 16) + 1))
    require(points["language-trim"] == [32, 160, 0x1680, *range(0x2000, 0x200B), 0x202F, 0x205F, 0x3000]
            and points["language-reject"] == [*range(32), *range(127, 160), 0x2028, 0x2029], "language rules")


def validate_transaction(rows):
    participants = ["root", "host-work", "host-tooling", "global"]
    phases = ["prepare", "apply", "verify", "commit", "after-commit", "publish", "cleanup"]
    journal = {"basename": ".agent-work-kit-txn", "format": "host-directory-v3", "marker": "committed",
               "plan": "plan", "temporary": "plan.tmp", "created": "created", "staged": "staged",
               "backup": "backup", "fingerprints": "fingerprints"}
    require(rows[:4] == [("participant", name, "external-copy" if name == "global" else "directory", str(i))
                         for i, name in enumerate(participants, 1)], "participants")
    require(rows[4:13] == [("journal", key, value, "-") for key, value in journal.items()], "journal")
    require(rows[13:20] == [("phase", name, "-", str(i)) for i, name in enumerate(phases, 1)]
            and rows[20:] == [("recovery", "uncommitted", "rollback", "-"),
                              ("recovery", "committed", "finish", "-")], "recovery")


def validate_policy(rows):
    targets = ["absent", "identical", "owned-different", "unknown-different", "unsafe"]
    keys = [("0", i, "not-inspected") for i in "01"] + [("1", i, t) for i in "01" for t in targets]
    require([row[:3] for row in rows] == keys, "global-policy")
    for enabled, interactive, target, action in rows:
        if enabled == "0":
            require(action == "skip", "disabled Global")
        elif target == "unknown-different":
            require(action == ("confirm" if interactive == "1" else "skip"), "foreign Global")
        else:
            require(action == {"absent": "install", "identical": "unchanged",
                               "owned-different": "replace", "unsafe": "reject"}[target], "Global action")


def load_contract(repository, *, raw=None):
    directory = repository / SOURCE
    tables = {name: read_table(directory, name, raw=raw) for name in HEADERS}
    validate_options(tables["options"])
    validate_identity(tables["identity"])
    validate_resources(tables["resources"])
    validate_state(tables["state"])
    validate_transaction(tables["transaction"])
    validate_policy(tables["global-policy"])
    return tables


def contract_hashes(repository):
    """Compare verified package members to independent checkout bytes."""
    raw = {}
    load_contract(repository, raw=raw)
    return {f"installer/common/{name}": hashlib.sha256(data).hexdigest() for name, data in raw.items()}


def verify_contract_entries(entries, expected):
    actual = {name: value for name, value in entries.items() if name.startswith("installer/common/")}
    if actual != expected or "installer/cli/options.tsv" in entries:
        raise ValueError("Package installer contract differs from repository")
