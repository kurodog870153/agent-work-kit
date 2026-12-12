"""Discover, clean-build and kernel-audit the current formal library.

No historical theorem inventory or count is used. Run from any directory with
python3 -B formal-verification/scripts/check.py. Semantic coverage needs review.
"""

from pathlib import Path
import re
import subprocess
import tomllib


ROOT = Path(__file__).resolve().parents[1]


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
        code = code_only(path.read_text())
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
