"""Validate Rust workspace results and installed Host evidence across both platforms."""

import argparse
import hashlib
import json
import sys
import zipfile
from pathlib import Path


sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "release"))
from host_simulation.simulation import required_scenario_names
from package_validation_results import validate_native_core_record

PLATFORMS = ("macos-arm64", "windows-x64-msvc")
HOSTS = ("codex", "claude")


def validate_package_results(directory, commit, run_id, attempt, platform):
    for phase in (f"{action}-{host}" for action in ("package-build", "package-integrity", "downloader")
                  for host in HOSTS):
        path = Path(directory) / f"{phase}.json"
        if not path.is_file():
            raise ValueError(f"Package evidence missing: {platform} {phase}")
        record = json.loads(path.read_text(encoding="utf-8"))
        if (not isinstance(record, dict) or record.get("phase") != phase or
                record.get("commit") != commit or record.get("run_id") != run_id or
                record.get("run_attempt") != attempt or record.get("platform") != platform or
                type(record.get("exit_code")) is not int or record["exit_code"] != 0):
            raise ValueError(f"Package evidence is incomplete, failed or has invalid provenance: {platform} {phase}")


def load_workspace_result(directory, commit, platform, run_id, attempt):
    paths = list(Path(directory).rglob("test-results.json"))
    if len(paths) != 1:
        raise ValueError(f"expected one Rust test evidence file under {directory}, found {len(paths)}")
    result = json.loads(paths[0].read_text(encoding="utf-8"))
    return validate_workspace_result(result, commit, platform, run_id, attempt, str(paths[0]))


def validate_workspace_result(result, commit, platform, run_id, attempt, label="Rust report"):
    tests = result.get("tests")
    phases = result.get("phases", {})
    docs = result.get("doc_tests")
    if (result.get("commit") != commit or result.get("platform") != platform or
            result.get("run_id") != run_id or result.get("run_attempt") != attempt or
            not result.get("test_ids_sha256") or result.get("status") != "passed" or
            not isinstance(tests, list) or not tests or result.get("test_count") != len(tests) or
            not isinstance(docs, dict) or docs.get("passed", 0) < 1 or docs.get("failed") != 0 or
            docs.get("ignored") != 0 or
            any(phases.get(phase, {}).get("status") != "passed" or
                "--workspace" not in phases[phase].get("command", [])
                for phase in ("test", "doc")) or
            any(not isinstance(test, dict) or not isinstance(test.get("id"), str) or not test["id"].strip() or
                test.get("outcome") != "passed" for test in tests)):
        raise ValueError(f"Rust workspace evidence is incomplete or failed: {label}")
    if any(type(docs.get(key)) is not int or docs[key] < 0 for key in ("passed", "failed", "ignored")):
        raise ValueError("Rust workspace evidence is incomplete or failed: invalid doc counts")
    identifiers = [test["id"] for test in tests]
    digest = hashlib.sha256("\n".join(sorted(identifiers)).encode()).hexdigest()
    counts = {outcome: sum(test["outcome"] == outcome for test in tests) for outcome in ("passed", "failed", "skipped")}
    recorded_counts = result.get("test_counts", {})
    if (len(set(identifiers)) != len(identifiers) or result["test_ids_sha256"] != digest or
            type(result.get("test_count")) is not int or recorded_counts != counts or
            any(type(recorded_counts.get(key)) is not int for key in counts)):
        raise ValueError("Rust workspace evidence is incomplete or failed: identity/count/digest mismatch")
    for phase in ("test", "doc"):
        if not complete_workspace_scope(phases[phase].get("command", []), phase, result.get("target")):
            raise ValueError("Rust workspace evidence is incomplete or failed: execution scope mismatch")
    return result


def complete_workspace_scope(command, phase, target):
    """Reject positional filters as well as named filters and partial packages."""
    prefix = ["cargo", "nextest", "run"] if phase == "test" else ["cargo", "test"]
    if not isinstance(command, list) or any(not isinstance(arg, str) for arg in command) or command[:len(prefix)] != prefix:
        return False
    required = {"--workspace", "--all-targets", "--all-features", "--ignore-default-filter"} if phase == "test" else {"--workspace", "--doc"}
    switches = required | {"--locked"} | ({"--no-fail-fast"} if phase == "test" else set())
    seen = set()
    index = len(prefix)
    while index < len(command):
        value = command[index]
        if value in switches:
            seen.add(value)
        elif value in ("--profile", "--target"):
            index += 1
            if index == len(command) or (value == "--profile" and (phase != "test" or command[index] != "ci")) or (value == "--target" and command[index] != target):
                return False
        else:
            return False
        index += 1
    return required <= seen


REQUIRED_EVIDENCE = ("work_commands", "skill_commands", "on_demand_sources", "discussion_versions",
                     "public_discovery_checked",
                     "independent_skills", "host_association_and_scoped_planning",
                     "host_scoped_acceptance_isolation", "host_impact_and_authorization",
                     "host_retire_external_stop", "host_criteria_and_resolved_review",
                     "host_preview_exact_candidate_resume", "host_task_preview_and_log",
                     "host_correction_preview",
                     "actual_success_and_error_wire_contracts_checked", "host_record_repair")


def complete_capability_scenarios(evidence, mode="binary"):
    cases = evidence.get("host_capability_scenarios")
    if not isinstance(cases, dict) or set(cases) != required_scenario_names(mode):
        return False
    return all(isinstance(case, dict) and case.get("status") == "passed" and
               isinstance(case.get("scripted_turns"), list) and bool(case["scripted_turns"]) and
               isinstance(case.get("observed_cli"), list) and
               all(isinstance(call, str) and ": exit " in call for call in case["observed_cli"]) and
               isinstance(case.get("assertions"), list) and bool(case["assertions"])
               for case in cases.values())


def complete_host_simulation(evidence, mode="binary"):
    if not isinstance(evidence, dict) or not complete_capability_scenarios(evidence, mode):
        return False
    if mode == "installed":
        return (evidence.get("physical_host_entries") == ["work", "tooling"] and
                evidence.get("entry_paths_from_non_install_cwd") is True and
                isinstance(evidence.get("binary_sha256"), dict) and
                bool(evidence["host_capability_scenarios"]["installed_runtime"]["observed_cli"]))
    if any(not evidence.get(key) for key in REQUIRED_EVIDENCE):
        return False
    repair = evidence["host_record_repair"]
    return (all(type(evidence[key]) is int and evidence[key] > 0 for key in ("work_commands", "skill_commands"))
            and evidence["public_discovery_checked"] is True and evidence["host_preview_exact_candidate_resume"] is True
            and isinstance(repair, dict) and repair.get("status") == "passed"
            and isinstance(repair.get("observed_cli"), list) and bool(repair["observed_cli"])
            and isinstance(repair.get("assertions"), list) and bool(repair["assertions"]))


def load_installed_host_evidence(directory, platform, commit, run_id, attempt):
    root = Path(directory)
    expected = {f"{host}-{platform}.json" for host in HOSTS}
    found = {path.name for path in root.glob("*.json")}
    if found != expected:
        raise ValueError(f"installed Host evidence is incomplete in {root}: {found}")
    outcomes = {}
    for host in HOSTS:
        record = json.loads((root / f"{host}-{platform}.json").read_text(encoding="utf-8"))
        evidence = record.get("simulation", {})
        if (record.get("host") != host or record.get("platform") != platform or
                record.get("commit") != commit or record.get("run_id") != run_id or
                record.get("run_attempt") != attempt or record.get("status") != "passed" or
                not record.get("version") or
                not record.get("zip") or not record.get("zip_sha256") or
                not complete_host_simulation(evidence, "installed")):
            raise ValueError(f"Host simulation evidence is invalid for {host} {platform}")
        outcomes[host] = record
    return outcomes


def workspace_differences(left, right):
    left_ids, right_ids = ({test["id"] for test in result["tests"]} for result in (left, right))
    differences = []
    if left_ids != right_ids:
        differences.append(f"macOS-only={sorted(left_ids - right_ids)}, Windows-only={sorted(right_ids - left_ids)}")
    for key in ("test_counts", "doc_tests"):
        if left[key] != right[key]:
            differences.append(f"{key}={left[key]}/{right[key]}")
    return differences


def validate_evidence(rust_directories, host_directories, commit, run_id, cli_attempts, package_attempts, binary_directories, package_directories, package_result_directories):
    from cli_validation_steps import consume_binaries
    results = {}
    for platform in PLATFORMS:
        rust = load_workspace_result(rust_directories[platform], commit, platform, run_id, cli_attempts[platform])
        producer = consume_binaries(binary_directories[platform], platform, commit, run_id, cli_attempts[platform])
        installed = load_installed_host_evidence(host_directories[platform], platform, commit, run_id, package_attempts[platform])
        validate_package_results(package_result_directories[platform], commit, run_id, package_attempts[platform], platform)
        native_path = Path(package_result_directories[platform]) / "installer-core.json"
        if not native_path.is_file():
            raise ValueError(f"Installer Core evidence missing: {platform}")
        cross_volume = validate_native_core_record(json.loads(native_path.read_text(encoding="utf-8")),
                                                   commit, run_id, package_attempts[platform], platform)
        print(f"{platform}: cross-volume recovery {cross_volume['status']}"
              + (f" ({cross_volume['reason']})" if cross_volume['status'] == 'skipped' else ""))
        if rust.get("target") != producer["target"] or rust.get("checkout_commit") != commit:
            raise ValueError("Rust report and binary producer source mismatch")
        for host, record in installed.items():
            from release_package_integrity import verify_binary_identity
            archive = Path(package_directories[platform]) / record["zip"]
            if archive.name != record["zip"] or archive.parent != Path(package_directories[platform]):
                raise ValueError("invalid installed ZIP path")
            verify_binary_identity(archive, producer)
            with zipfile.ZipFile(archive) as stream:
                info = json.loads(stream.read("release-info.json"))
            if (info.get("commit") != commit or info.get("target") != producer["target"] or
                    info.get("host") != host or info.get("version") != record["version"] or
                    hashlib.sha256(archive.read_bytes()).hexdigest() != record["zip_sha256"]):
                raise ValueError("installed ZIP identity mismatch")
            if (record.get("producer_attempt") != cli_attempts[platform] or
                    record.get("binary_sha256") != producer["sha256"] or
                    record["simulation"].get("binary_sha256") != producer["sha256"] or
                    record["simulation"].get("producer_attempt") != cli_attempts[platform]):
                raise ValueError(f"installed binary provenance mismatch: {host} {platform}")
        results[platform] = rust
        print(f"{platform}: {rust['test_count']} Rust tests, {rust['doc_tests']['passed']} doc tests; binary and installed identity valid")
    differences = workspace_differences(*(results[platform] for platform in PLATFORMS))
    if differences:
        raise ValueError("cross-platform Rust mismatch: " + "; ".join(differences))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for platform in PLATFORMS:
        parser.add_argument(f"--rust-{platform}", required=True, type=Path)
        parser.add_argument(f"--binary-{platform}", required=True, type=Path)
        parser.add_argument(f"--package-{platform}", required=True, type=Path)
        parser.add_argument(f"--package-results-{platform}", required=True, type=Path)
        parser.add_argument(f"--installed-host-{platform}", required=True, type=Path)
        parser.add_argument(f"--cli-attempt-{platform}", required=True)
        parser.add_argument(f"--package-attempt-{platform}", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--run-id", required=True)
    args = parser.parse_args()
    rust = {platform: getattr(args, f"rust_{platform.replace('-', '_')}") for platform in PLATFORMS}
    hosts = {platform: getattr(args, f"installed_host_{platform.replace('-', '_')}") for platform in PLATFORMS}
    cli_attempts = {platform: getattr(args, f"cli_attempt_{platform.replace('-', '_')}") for platform in PLATFORMS}
    package_attempts = {platform: getattr(args, f"package_attempt_{platform.replace('-', '_')}") for platform in PLATFORMS}
    validate_evidence(rust, hosts, args.commit, args.run_id, cli_attempts, package_attempts,
                      {platform: getattr(args, f"binary_{platform.replace('-', '_')}") for platform in PLATFORMS},
                      {platform: getattr(args, f"package_{platform.replace('-', '_')}") for platform in PLATFORMS},
                      {platform: getattr(args, f"package_results_{platform.replace('-', '_')}") for platform in PLATFORMS})


if __name__ == "__main__":
    main()
