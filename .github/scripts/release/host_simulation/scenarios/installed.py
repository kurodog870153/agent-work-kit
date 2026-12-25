"""Deployment checks against the actual validated producer."""

import os
import sys
import tempfile
from pathlib import Path

from release_package_integrity import path_hash

from ..cli import Cli, check, request
from ..evidence import scenario_evidence
from ..installed_entry import read_installed_entry
from ..records import data_root, discussion_draft, get_record


def installed_smoke(host_skills_dir):
    """Only deployment risks, after actual producer/ZIP/installed identity checks."""
    release_scripts = Path(__file__).resolve().parents[2]
    sys.path.insert(0, str(release_scripts.parent / "ci"))
    from cli_validation_steps import consume_binaries
    identity_path = Path(os.environ["VALIDATED_BINARY_IDENTITY"])
    platform = "windows-x64-msvc" if sys.platform == "win32" else "macos-arm64"
    identity = consume_binaries(identity_path.parent, platform, os.environ["GITHUB_SHA"],
                                os.environ["GITHUB_RUN_ID"], os.environ["BINARY_PRODUCER_ATTEMPT"])
    paths = {name: read_installed_entry(host_skills_dir, name) for name in ("work", "tooling")}
    check(paths["work"]["state"] == paths["tooling"]["state"], "mixed installed state")
    for name in ("work", "skill"):
        check(path_hash(paths["work"][name]) == identity["sha256"][name],
              f"installed {name} differs from simulated binary")
    evidence = {"physical_host_entries": ["work", "tooling"], "entry_paths_from_non_install_cwd": True,
                "binary_sha256": identity["sha256"], "producer_attempt": identity["producer_attempt"]}
    with tempfile.TemporaryDirectory(prefix="installed-host-smoke-") as directory:
        scratch = Path(directory)
        work, skill = Cli(paths["work"]["work"], scratch), Cli(paths["work"]["skill"], scratch)
        for name in ("work", "tooling"):
            own = paths[name]
            check(skill.ok("discover", "--install", own["install"], "--skill", name)["children"],
                  f"installed {name} discovery")
            resolved = skill.ok("resolve", "--install", own["install"], "--request", "-",
                                stdin=request(schema="skill-resolve-request", selections=[{"skill": name}]))
            check({source["source"] for source in resolved["sources"]} == {
                "shared:bootstrap.md", f"skill({name}):instructions/instructions.md"}, "independent installed sources")
        root = scratch / "project"
        root.mkdir()
        draft = discussion_draft("Preserve the installed Host request")
        work.ok("discussion", "create", "--project-root", root, "--request", "-", stdin=request(**draft))
        actual = get_record(work, root, "discussion", draft["id"], "all")
        check(actual["requests"] == draft["requests"], "installed formal write/read changed requests")
        store = data_root(root)
        check((store / "records" / "discussion" / draft["id"] / "v0001.json").is_file()
              and (store / "lock").is_file()
              and {entry.name for entry in store.iterdir()} == {"records", "lock"}
              and set(root.iterdir()) == {store}
              and set(scratch.iterdir()) == {root}, "installed Work data did not stay under the selected project")
        scenario_evidence(evidence, "installed_runtime", [
            "Read physical Host entries and same-install Shared/Root/CLI paths.",
            "Independently resolve each Skill; execute representative formal write/read from another CWD.",
        ], skill.calls + work.calls, ["Producer hashes match installed bytes", "Physical entries and same root",
                                     "Independent Work/Tooling", "Original request round trip",
                                     "Record and lock under project/.work; no temporary request or CWD store"])
    return evidence
