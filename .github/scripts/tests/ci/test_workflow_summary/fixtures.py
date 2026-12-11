"""Fresh synthetic inputs shared by the Summary tests."""


def run_env(*, run_id=4, attempt=2, **overrides):
    return {
        "GITHUB_REPOSITORY": "owner/repo",
        "GITHUB_SHA": "a" * 40,
        "GITHUB_REF": "refs/heads/main",
        "GITHUB_EVENT_NAME": "workflow_dispatch",
        "GITHUB_RUN_ID": str(run_id),
        "GITHUB_RUN_ATTEMPT": str(attempt),
        "GITHUB_STEP_SUMMARY": "unused.md",
        **overrides,
    }


def simulation_payload(mode, hashes=None, attempt=1):
    from strict_validation_evidence import REQUIRED_EVIDENCE, required_scenario_names

    scenarios = {name: {"status": "passed", "scripted_turns": ["input"],
                        "observed_cli": ["work status: exit 0"], "assertions": ["verified"]}
                 for name in required_scenario_names(mode)}
    if mode == "installed":
        return {"host_capability_scenarios": scenarios, "physical_host_entries": ["work", "tooling"],
                "entry_paths_from_non_install_cwd": True, "binary_sha256": hashes,
                "producer_attempt": str(attempt)}
    result = dict.fromkeys(REQUIRED_EVIDENCE, True)
    result.update(work_commands=1, skill_commands=1,
                  host_capability_scenarios=scenarios,
                  host_record_repair={"status": "passed", "observed_cli": ["work status: exit 0"],
                                      "assertions": ["verified"]})
    return result
