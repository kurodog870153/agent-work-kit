"""Discover, clean-build and kernel-audit the current formal library.

No historical theorem inventory or count is used. Run from any directory with
python3 -B formal-verification/scripts/check.py. Semantic coverage needs review.
"""

from pathlib import Path
import re
import subprocess
import tomllib
import sys


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parent / ".github/scripts/release"))
from installer_contract import load_contract


def installer_projection(tables):
    """Render only finite typed data. No proof or executable syntax comes from TSV."""
    def constructor(value):
        first, *rest = value.split("-")
        return "." + first + "".join(part.capitalize() for part in rest)

    def literal(value):
        return '"' + value + '"'

    def render(name, row):
        fields = list(map(literal, row))
        if name == "options":
            fields[3] = row[3]
        elif name == "identity":
            fields[0] = constructor(row[0])
        elif name == "resources":
            fields[0] = constructor(row[0])
            fields[-1] = constructor(row[-1])
        elif name == "transaction":
            fields[3] = "none" if row[3] == "-" else "some " + row[3]
        elif name == "global-policy":
            fields[0:2] = ["true" if value == "1" else "false" for value in row[:2]]
            fields[2] = "none" if row[2] == "not-inspected" else "some " + constructor(
                "unsafe-target" if row[2] == "unsafe" else row[2])
            fields[3] = constructor(row[3])
        return "  ⟨" + ", ".join(fields) + "⟩"

    definitions = []
    for table, name, type_name in (
            ("options", "options", "OptionRow"), ("identity", "identities", "HostRow"),
            ("resources", "resources", "ResourceRow"), ("state", "state", "StateRow"),
            ("transaction", "transactions", "TransactionRow"), ("global-policy", "policy", "PolicyRow")):
        rows = ",\n".join(render(table, row) for row in tables[table])
        definitions.append(f"def {name} : List {type_name} := [\n{rows}\n]")
    ranges = ",\n".join(f'  ⟨"{kind}", {int(first, 16)}, {int(last, 16)}⟩'
                         for kind, first, last in tables["state"] if kind.startswith("language-"))
    definitions.append(f"def languageRanges : List LanguageRange := [\n{ranges}\n]")
    limit = next(value for _, name, value in tables["state"] if name == "language-max-utf8-bytes")
    definitions.append(f"def languageLimit : Nat := {int(limit)}")
    return "\n\n".join(definitions) + "\n"


def verify_installer_projection():
    file = ROOT / "AgentWorkKit/Installer/Contract.lean"
    source = file.read_text(encoding="utf-8")
    start, end = "-- BEGIN INSTALLER DATA\n", "-- END INSTALLER DATA\n"
    if source.count(start) != 1 or source.count(end) != 1 or (
            source.partition(start)[2].partition(end)[0] != installer_projection(load_contract(ROOT.parent))):
        raise ValueError("Installer contract projection differs from source")


def run(*args: str) -> None:
    subprocess.run(args, cwd=ROOT, check=True)


def code_only(source: str) -> str:
    """Blank nested Lean comments and string literals, retaining line breaks."""
    result = []
    pos = depth = 0
    while pos < len(source):
        if source.startswith("/-", pos):
            depth += 1
            result.append("  ")
            pos += 2
        elif depth and source.startswith("-/", pos):
            depth -= 1
            result.append("  ")
            pos += 2
        elif depth:
            result.append("\n" if source[pos] == "\n" else " ")
            pos += 1
        elif source.startswith("--", pos):
            end = source.find("\n", pos)
            if end < 0:
                end = len(source)
            result.append(" " * (end - pos))
            pos = end
        elif source[pos] == '"':
            result.append(" ")
            pos += 1
            while pos < len(source):
                ch = source[pos]
                result.append("\n" if ch == "\n" else " ")
                pos += 1
                if ch == "\\" and pos < len(source):
                    result.append(" ")
                    pos += 1
                elif ch == '"':
                    break
            else:
                raise ValueError("unterminated string")
        else:
            result.append(source[pos])
            pos += 1
    if depth:
        raise ValueError("unterminated comment")
    return "".join(result)


def discover() -> list[str]:
    verify_installer_projection()
    if (ROOT / "lakefile.lean").exists():
        raise ValueError("executable Lake configuration requires a new integrity review")
    config = tomllib.loads((ROOT / "lakefile.toml").read_text())
    if config.get("leanOptions") != {"autoImplicit": False, "warningAsError": True}:
        raise ValueError("unreviewed Lean options; kernel checks and warnings must remain enabled")
    if config.get("defaultTargets") != ["AgentWorkKit"]:
        raise ValueError("default build must include the formal root")
    for path in ROOT.rglob("*.lean"):
        relative = path.relative_to(ROOT)
        if relative.parts[0] in {".lake", "scripts"}:
            continue
        if relative.parts[0] != "AgentWorkKit" and relative != Path("AgentWorkKit.lean"):
            raise ValueError(f"formal source outside the audited library: {relative}")
    sources = [ROOT / "AgentWorkKit.lean", *sorted((ROOT / "AgentWorkKit").rglob("*.lean"))]
    modules = []
    forbidden = re.compile(
        r"\b(sorry|admit|sorryAx|axiom|unsafe|partial|native_decide)\b"
        r"|\bdecide\s*\+native\b|\b(set_option|initialize|run_elab|elab|macro)\b"
    )
    for path in sources:
        if path.is_symlink() or any(parent.is_symlink() for parent in path.parents if parent != ROOT):
            raise ValueError(f"formal source cannot be a symlink: {path}")
        code = code_only(path.read_text(encoding="utf-8"))
        if match := forbidden.search(code):
            raise ValueError(f"forbidden proof/source mechanism in {path}: {match.group()}")
        if re.search(r"\bimport\s+(?:all\s+)?scripts\.", code):
            raise ValueError(f"formal model depends on audit tooling: {path}")
        if path != ROOT / "AgentWorkKit.lean" and not re.search(r"\b(theorem|lemma)\s+", code):
            raise ValueError(f"business module has no stated property: {path.relative_to(ROOT)}")
        modules.append(".".join(path.relative_to(ROOT).with_suffix("").parts))
    if len(modules) < 2:
        raise ValueError("no business modules discovered")
    return modules


def main() -> None:
    modules = discover()
    run("lake", "clean", "agent-work-kit")
    run("lake", "build")
    run("lake", "env", "lean", "--run", "scripts/audit.lean", *modules)


if __name__ == "__main__":
    main()
