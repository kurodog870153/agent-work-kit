"""Prepare pinned upstream dependencies and run the formal integrity check."""

import os
import re
import subprocess
import tomllib

import check


def main() -> None:
    modules = check.discover()
    with (check.ROOT / "lakefile.toml").open("rb") as stream:
        config = tomllib.load(stream)
    versions = {package["name"]: package["rev"] for package in config["require"]}
    subprocess.run(
        ["lake", "update"], cwd=check.ROOT, check=True,
        env={**os.environ, "MATHLIB_NO_CACHE_ON_UPDATE": "1"},
    )
    check.run("lake", "--version")
    check.run("lake", "env", "lean", "--version")
    for package in ("mathlib", "cslib"):
        version = versions[package]
        source = check.ROOT / ".lake/packages" / package
        result = subprocess.run(
            ["git", "-C", str(source), "rev-parse", "HEAD", f"refs/tags/{version}^0"],
            cwd=check.ROOT, check=True, capture_output=True, text=True,
        )
        revision, tagged_revision = result.stdout.splitlines()
        print(f"{package}: {version} ({revision})", flush=True)
        if revision != tagged_revision:
            raise SystemExit(f"{package}: expected {version} ({tagged_revision}), got {revision}")
    # Only request the official cache for directly imported Mathlib modules.
    # CSLib and uncached dependencies build from source; project outputs are cleaned.
    imports = set()
    for module in modules:
        source = check.ROOT.joinpath(*module.split(".")).with_suffix(".lean")
        imports.update(re.findall(
            r"\bimport\s+(?:all\s+)?(Mathlib\.[\w.]+)", check.code_only(source.read_text(encoding="utf-8")),
        ))
    if imports:
        check.run("lake", "exe", "cache", "get", "--repo=leanprover-community/mathlib4",
                  "--cache-from=master", *sorted(imports))
    check.main()


if __name__ == "__main__":
    main()
