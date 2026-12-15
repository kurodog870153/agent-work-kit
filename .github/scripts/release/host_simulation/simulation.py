"""Coordinate source and installed Host simulation."""

import os
import tempfile
from pathlib import Path

from .cli import Cli, check, request
from .evidence import scenario_names
from .installed_entry import read_installed_entry
from .records import data_root
from .scenarios.capability import (
    capability_boundary_scenarios, reassess_material_changes, resume_formal_decisions,
    review_exact_task_candidate, separate_operation_authorization,
)
from .scenarios.correction import correction_preview
from .scenarios.discovery import cli_contract_smoke, on_demand_loading
from .scenarios.installed import installed_smoke
from .scenarios.repair import record_repair_scenario
from .scenarios.temporary_storage import exercise_transport, reject_unsafe_paths


def binary_simulation(work_binary=None, skill_binary=None, skills_dir=None, host_skills_dir=None):
    evidence = {}
    with tempfile.TemporaryDirectory(prefix="host-simulation-") as directory:
        scratch = Path(directory)
        if host_skills_dir is not None:
            check(work_binary is None and skill_binary is None and skills_dir is None,
                  "installed Host simulation must use only entry paths")
            work_paths = read_installed_entry(host_skills_dir, "work")
            tooling_paths = read_installed_entry(host_skills_dir, "tooling")
            check(work_paths["state"] == tooling_paths["state"], "mixed installation entries")
            work_binary, skill_binary, skills_dir = work_paths["work"], work_paths["skill"], work_paths["install"]
            tooling = Cli(tooling_paths["skill"], scratch)
            tooling.ok("discover", "--install", tooling_paths["install"], "--skill", "tooling")
            tooling.ok("resolve", "--install", tooling_paths["install"], "--request", "-",
                       stdin=request(schema="skill-resolve-request", selections=[{"skill": "tooling", "nodes": [""]}]))
            evidence["physical_host_entries"] = ["work", "tooling"]
            evidence["entry_paths_from_non_install_cwd"] = True
        else:
            check(all(value is not None for value in (work_binary, skill_binary, skills_dir)),
                  "source simulation requires explicit binaries and source root")
        work, skill = Cli(work_binary, scratch), Cli(skill_binary, scratch)
        skills_dir = Path(skills_dir).resolve()
        cli_contract_smoke(work, skill, evidence)
        skill.ok("validate", "--install", skills_dir)
        on_demand_loading(skill, skills_dir, scratch, evidence)
        record_repair_scenario(work, scratch, evidence)
        exercise_transport(work, scratch, evidence)
        reject_unsafe_paths(work, scratch, evidence)
        root = scratch / "project"
        root.mkdir()
        capability_boundary_scenarios(work, skill, skills_dir, root, evidence)
        separate_operation_authorization(work, root, evidence)
        resume_formal_decisions(work, root, evidence)
        review_exact_task_candidate(work, skill, skills_dir, root, evidence)
        correction_preview(work, root, evidence)
        reassess_material_changes(work, root, evidence)
        check(set(evidence["host_capability_scenarios"]) == scenario_names(binary_simulation),
              "incomplete Host capability scenarios")
        store = data_root(root)
        check((store / "lock").is_file() and set(root.iterdir()) == {store}
              and not data_root(scratch).exists(),
              "Work data did not stay under the selected project")
    return evidence


def run(work_binary=None, skill_binary=None, skills_dir=None, host_skills_dir=None):
    if host_skills_dir is not None and os.environ.get("VALIDATED_BINARY_IDENTITY"):
        check(work_binary is None and skill_binary is None and skills_dir is None,
              "installed Host smoke uses only physical entry paths")
        return installed_smoke(host_skills_dir)
    # Without a validated producer, retain the full installed simulation.
    return binary_simulation(work_binary, skill_binary, skills_dir, host_skills_dir)


def required_scenario_names(mode):
    """Read literal cases for the requested executable simulation."""
    return scenario_names(installed_smoke if mode == "installed" else binary_simulation)
