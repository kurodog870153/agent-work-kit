"""Check that Rust workspace evidence and installed Host simulation stay distinct."""

import copy
import hashlib
import json
import stat
import sys
import zipfile
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ci"))
from strict_validation_evidence import PLATFORMS, HOSTS, REQUIRED_EVIDENCE, validate_evidence, validate_package_results
from cli_validation_steps import TARGETS, binary_hashes
from package_validation_results import CROSS_VOLUME_SKIP_REASON, PACKAGE_HOST_PHASES, platform_installer_phases
from host_simulation.simulation import required_scenario_names
COMMIT = "a" * 40


class RustValidationEvidenceTests(unittest.TestCase):
    def test_requires_platform_installer_evidence_for_the_selected_attempt(self):
        with tempfile.TemporaryDirectory() as directory:
            self.fixture(Path(directory))
            windows = "windows-x64-msvc"
            results = self.package_results[windows]
            path = results / "windows-powershell-batch-claude.json"
            original = json.loads(path.read_text(encoding="utf-8"))
            for field, value in (("phase", "windows-powershell-batch-codex"), ("platform", "macos-arm64"),
                                 ("commit", "other"), ("run_id", "124"), ("run_attempt", "2"), ("exit_code", 1)):
                with self.subTest(field=field):
                    path.write_text(json.dumps({**original, field: value}), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid provenance"):
                        validate_package_results(results, COMMIT, "123", "1", windows)
            path.unlink()
            with self.assertRaisesRegex(ValueError, "Package evidence missing"):
                validate_package_results(results, COMMIT, "123", "1", windows)
            path.write_text(json.dumps(original), encoding="utf-8")
            unexpected = self.package_results["macos-arm64"] / path.name
            unexpected.write_text(json.dumps(original), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Unexpected platform installer evidence"):
                validate_package_results(unexpected.parent, COMMIT, "123", "1", "macos-arm64")

    def fixture(self, root):
        rust, hosts, self.binaries, self.packages, self.package_results = {}, {}, {}, {}, {}
        def scenarios(mode):
            return {name: {"status": "passed", "scripted_turns": ["input"],
                           "observed_cli": ["work status: exit 0"], "assertions": ["actual assertion"]}
                    for name in required_scenario_names(mode)}
        for platform in PLATFORMS:
            rust[platform] = root / platform / "rust"
            hosts[platform] = root / platform / "installed-host"
            self.binaries[platform] = root / platform / "binary"
            self.packages[platform] = root / platform / "packages"
            self.packages[platform].mkdir(parents=True)
            self.package_results[platform] = root / platform / "package-results"
            self.package_results[platform].mkdir()
            native = {"phase": "installer-core", "exit_code": 0, "commit": COMMIT, "run_id": "123",
                      "run_attempt": "1", "platform": platform, "cross_volume_recovery": {"status": "passed"}}
            (self.package_results[platform] / "installer-core.json").write_text(json.dumps(native), encoding="utf-8")
            phases = (*(f"{action}-{host}" for action in PACKAGE_HOST_PHASES for host in HOSTS),
                      *platform_installer_phases(platform))
            for phase in phases:
                record = {"phase": phase, "exit_code": 0, "commit": COMMIT, "run_id": "123",
                          "run_attempt": "1", "platform": platform}
                (self.package_results[platform] / f"{phase}.json").write_text(json.dumps(record), encoding="utf-8")
            (rust[platform] / ".ci-results").mkdir(parents=True)
            hosts[platform].mkdir()
            self.binaries[platform].mkdir()
            suffix = ".exe" if platform.startswith("windows") else ""
            for name in ("work", "skill"):
                (self.binaries[platform] / (name + suffix)).write_bytes(name.encode())
            hashes = binary_hashes(self.binaries[platform], platform)
            simulation = {key: True for key in REQUIRED_EVIDENCE}
            simulation.update(independent_skills=["work", "tooling"], work_commands=1, skill_commands=1, on_demand_sources=1, discussion_versions=1, host_capability_scenarios=scenarios("binary"),
                              host_record_repair={"status": "passed", "observed_cli": ["work record validate: exit 0"],
                                                  "assertions": ["bytes unchanged"]})
            producer = {"platform": platform, "target": TARGETS[platform], "commit": COMMIT,
                        "run_id": "123", "producer_attempt": "1", "status": "passed", "sha256": hashes,
                        "simulation": simulation, "environment": {"checkout_commit": COMMIT, "platform": platform,
                        "target": TARGETS[platform], "rustc": "rustc test", "cargo": "cargo test",
                        "runner_os": "native", "runner_arch": "native", "runner_image": "test"}}
            (self.binaries[platform] / "binary-identity.json").write_text(json.dumps(producer), encoding="utf-8")
            tests = [{"id": "skill-model::test_one", "outcome": "passed"}, {"id": "work-cli::test_two", "outcome": "passed"}]
            result = {"schema_version": 1, "commit": COMMIT, "platform": platform, "run_id": "123", "run_attempt": "1", "status": "passed",
                      "target": TARGETS[platform], "checkout_commit": COMMIT, "test_count": len(tests),
                      "test_counts": {"passed": len(tests), "failed": 0, "skipped": 0},
                      "test_ids_sha256": hashlib.sha256("\n".join(sorted(t["id"] for t in tests)).encode()).hexdigest(),
                      "tests": tests, "doc_tests": {"passed": 1, "failed": 0, "ignored": 0},
                      "phases": {"test": {"phase": "test", "status": "passed", "exit_code": 0, "duration_seconds": 1, "command": ["cargo", "nextest", "run", "--workspace", "--all-targets", "--all-features", "--ignore-default-filter"]},
                                 "doc": {"phase": "doc", "status": "passed", "exit_code": 0, "duration_seconds": 1, "command": ["cargo", "test", "--workspace", "--doc"]}}}
            result["phases"]["test"]["command"] += ["--locked", "--profile", "ci", "--no-fail-fast"]
            result["phases"]["doc"]["command"].append("--locked")
            if platform.startswith("windows"):
                for record in result["phases"].values():
                    record["command"] += ["--target", TARGETS[platform]]
            (rust[platform] / ".ci-results/test-results.json").write_text(json.dumps(result), encoding="utf-8")
            for host in HOSTS:
                archive = self.packages[platform] / f"{host}.zip"
                files = {f"bin/{name}{suffix}": name.encode() for name in ("work", "skill")}
                files["release-info.json"] = json.dumps({"commit": COMMIT, "target": TARGETS[platform], "host": host, "version": "1.0.0"}).encode()
                files["SHA256SUMS"] = "".join(f"{hashlib.sha256(value).hexdigest()}  {name}\n" for name, value in sorted(files.items())).encode()
                with zipfile.ZipFile(archive, "x") as stream:
                    for name, value in files.items():
                        member = zipfile.ZipInfo(name)
                        member.external_attr = (stat.S_IFREG | 0o755) << 16
                        stream.writestr(member, value)
                content = {"host": host, "platform": platform, "commit": COMMIT, "run_id": "123", "run_attempt": "1",
                           "status": "passed", "version": "1.0.0", "zip": archive.name, "zip_sha256": hashlib.sha256(archive.read_bytes()).hexdigest(),
                           "producer_attempt": "1", "binary_sha256": hashes,
                           "simulation": {"physical_host_entries": ["work", "tooling"], "entry_paths_from_non_install_cwd": True,
                                          "producer_attempt": "1", "binary_sha256": hashes, "host_capability_scenarios": scenarios("installed")}}
                (hosts[platform] / f"{host}-{platform}.json").write_text(json.dumps(content), encoding="utf-8")
        return rust, hosts

    def test_valid_evidence_for_both_platforms_and_hosts(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            validate_evidence(rust, hosts, COMMIT, "123", dict.fromkeys(PLATFORMS, "1"), dict.fromkeys(PLATFORMS, "1"), self.binaries, self.packages, self.package_results)

    def test_consumer_rerun_keeps_the_original_valid_producer(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            for platform in PLATFORMS:
                for path in self.package_results[platform].glob("*.json"):
                    record = json.loads(path.read_text(encoding="utf-8"))
                    record["run_attempt"] = "2"
                    path.write_text(json.dumps(record), encoding="utf-8")
                for path in hosts[platform].glob("*.json"):
                    record = json.loads(path.read_text(encoding="utf-8"))
                    record["run_attempt"] = "2"
                    path.write_text(json.dumps(record), encoding="utf-8")
            validate_evidence(rust, hosts, COMMIT, "123", dict.fromkeys(PLATFORMS, "1"),
                              dict.fromkeys(PLATFORMS, "2"), self.binaries, self.packages, self.package_results)

    def test_every_package_phase_requires_success_and_matching_provenance(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            for platform in PLATFORMS:
                for path in self.package_results[platform].glob("*.json"):
                    if path.stem == "installer-core":
                        continue
                    original = path.read_text(encoding="utf-8")
                    record = json.loads(original)
                    variants = [None, "{", "[]"]
                    for field in ("phase", "commit", "run_id", "run_attempt", "platform", "exit_code"):
                        missing = record.copy()
                        del missing[field]
                        variants.append(json.dumps(missing))
                        for value in ((7, False, "0", None) if field == "exit_code" else ("other", None)):
                            variants.append(json.dumps({**record, field: value}))
                    for variant in variants:
                        with self.subTest(platform=platform, phase=path.stem, variant=variant):
                            if variant is None:
                                path.unlink()
                            else:
                                path.write_text(variant, encoding="utf-8")
                            with self.assertRaises(ValueError):
                                validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts,
                                                  self.binaries, self.packages, self.package_results)
                            path.write_text(original, encoding="utf-8")

    def test_nonpassing_rust_test_evidence_is_rejected_even_with_passed_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = rust["windows-x64-msvc"] / ".ci-results/test-results.json"
            original = path.read_text(encoding="utf-8")
            for change in ("failed", "cancelled", "timed_out", "skipped", "unknown", "missing_outcome",
                           "ignored_doc", "missing_doc_count"):
                with self.subTest(change=change):
                    result = json.loads(original)
                    if change == "ignored_doc":
                        result["doc_tests"]["ignored"] = 1
                    elif change == "missing_doc_count":
                        del result["doc_tests"]["ignored"]
                    elif change == "missing_outcome":
                        del result["tests"][0]["outcome"]
                    else:
                        result["tests"][0]["outcome"] = change
                    path.write_text(json.dumps(result), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_missing_new_host_scenario_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            result = json.loads(path.read_text(encoding="utf-8"))
            for key in ("physical_host_entries", "entry_paths_from_non_install_cwd", "binary_sha256", "host_capability_scenarios"):
                with self.subTest(key=key):
                    broken = {**result, "simulation": {k: v for k, v in result["simulation"].items() if k != key}}
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid"):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_incomplete_query_or_repair_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = self.binaries["windows-x64-msvc"] / "binary-identity.json"
            original = json.loads(path.read_text(encoding="utf-8"))
            for key in REQUIRED_EVIDENCE:
                with self.subTest(key=key):
                    broken = copy.deepcopy(original)
                    del broken["simulation"][key]
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.assertRaises(ValueError):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_missing_or_failed_named_capability_scenario_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            original = path.read_text(encoding="utf-8")
            for change in ("missing", "failed", "no_assertions"):
                with self.subTest(change=change):
                    result = json.loads(original)
                    cases = result["simulation"]["host_capability_scenarios"]
                    if change == "missing":
                        del cases["installed_runtime"]
                    elif change == "failed":
                        cases["installed_runtime"]["status"] = "failed"
                    else:
                        cases["installed_runtime"]["assertions"] = []
                    path.write_text(json.dumps(result), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid"):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_identity_counts_scope_and_cross_platform_differences_fail_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = rust["windows-x64-msvc"] / ".ci-results/test-results.json"
            original = json.loads(path.read_text(encoding="utf-8"))
            for change in ("duplicate", "digest", "count", "scope", "positional_filter", "default_filter", "different_identity", "docs", "phase_exit",
                       "phase_name", "extra_phase", "checkout", "target", "missing_target"):
                with self.subTest(change=change):
                    broken = copy.deepcopy(original)
                    if change == "duplicate": broken["tests"][1] = broken["tests"][0].copy()
                    elif change == "digest": broken["test_ids_sha256"] = "wrong"
                    elif change == "count": broken["test_counts"]["passed"] += 1
                    elif change == "scope": broken["phases"]["test"]["command"] += ["-p", "work-cli"]
                    elif change == "positional_filter": broken["phases"]["test"]["command"] += ["one_test"]
                    elif change == "default_filter": broken["phases"]["test"]["command"].remove("--ignore-default-filter")
                    elif change == "phase_exit": broken["phases"]["test"]["exit_code"] = 1
                    elif change == "phase_name": broken["phases"]["test"]["phase"] = "doc"
                    elif change == "extra_phase": broken["phases"]["retired"] = broken["phases"]["test"].copy()
                    elif change == "checkout": broken["checkout_commit"] = "b" * 40
                    elif change == "target": broken["target"] = "aarch64-apple-darwin"
                    elif change == "missing_target": del broken["phases"]["test"]["command"][-2:]
                    elif change == "docs": broken["doc_tests"]["passed"] += 1
                    else:
                        broken["tests"][0]["id"] = "different::identity"
                        broken["test_ids_sha256"] = hashlib.sha256("\n".join(sorted(t["id"] for t in broken["tests"])).encode()).hexdigest()
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.assertRaises(ValueError):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_binary_and_installed_provenance_and_tamper_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = self.binaries["windows-x64-msvc"] / "binary-identity.json"
            original = path.read_text(encoding="utf-8")
            for field in ("run_id", "producer_attempt", "commit", "target"):
                broken = json.loads(original)
                broken[field] = "wrong"
                path.write_text(json.dumps(broken), encoding="utf-8")
                with self.subTest(field=field), self.assertRaises(ValueError):
                    validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)
            path.write_text(original, encoding="utf-8")
            (path.parent / "work.exe").write_bytes(b"tampered")
            with self.assertRaises(ValueError):
                validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)

    def test_missing_or_mismatched_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, "different-commit", "123", attempts, attempts, self.binaries, self.packages, self.package_results)
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, COMMIT, "different-run", attempts, attempts, self.binaries, self.packages, self.package_results)
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, COMMIT, "123", dict.fromkeys(PLATFORMS, "2"), attempts, self.binaries, self.packages, self.package_results)
            failed_path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            failed = json.loads(failed_path.read_text(encoding="utf-8"))
            failed["status"] = "failed"
            failed_path.write_text(json.dumps(failed), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "invalid"):
                validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)
            failed_path.unlink()
            with self.assertRaisesRegex(ValueError, "incomplete"):
                validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)


    def test_cross_volume_environment_exception_does_not_allow_missing_or_failed_evidence(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            for platform in PLATFORMS:
                path = self.package_results[platform] / "installer-core.json"
                original = json.loads(path.read_text(encoding="utf-8"))
                skipped = {**original, "cross_volume_recovery": {"status": "skipped", "reason": CROSS_VOLUME_SKIP_REASON}}
                path.write_text(json.dumps(skipped), encoding="utf-8")
                validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)
                for broken in ({**skipped, "exit_code": 7}, {**skipped, "exit_code": False},
                               {**skipped, "run_attempt": "2"}, {**skipped, "run_id": "other"},
                               {**skipped, "commit": "other"}, {**skipped, "platform": "other"},
                               {**skipped, "cross_volume_recovery": {"status": "skipped"}},
                               {**skipped, "cross_volume_recovery": {"status": "skipped", "reason": "assertion failed"}},
                               {**skipped, "cross_volume_recovery": {"status": "unavailable"}}):
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.subTest(platform=platform, broken=broken), self.assertRaises(ValueError):
                        validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)
                path.unlink()
                with self.assertRaisesRegex(ValueError, "Installer Core evidence missing"):
                    validate_evidence(rust, hosts, COMMIT, "123", attempts, attempts, self.binaries, self.packages, self.package_results)
                path.write_text(json.dumps(original), encoding="utf-8")


if __name__ == "__main__":
    unittest.main()
