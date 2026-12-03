"""Check that Rust workspace evidence and installed Host simulation stay distinct."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ci"))
from rust_validation_evidence import PLATFORMS, HOSTS, REQUIRED_EVIDENCE, validate_evidence


class RustValidationEvidenceTests(unittest.TestCase):
    def fixture(self, root):
        rust = {}
        hosts = {}
        for platform in PLATFORMS:
            rust[platform] = root / platform / "rust"
            hosts[platform] = root / platform / "installed-host"
            (rust[platform] / ".ci-results").mkdir(parents=True)
            hosts[platform].mkdir()
            result = {"commit": "abc123", "platform": platform, "run_id": "123", "run_attempt": "1", "status": "passed", "target": platform,
                      "test_count": 2, "test_ids_sha256": "digest",
                      "tests": [{"id": "skill-model::test_one", "outcome": "passed"},
                                {"id": "work-cli::test_two", "outcome": "passed"}],
                      "doc_tests": {"passed": 1, "failed": 0, "ignored": 0},
                      "phases": {phase: {"status": "passed", "command": ["cargo", "--workspace"]}
                                 for phase in ("compile", "test", "doc")}}
            (rust[platform] / ".ci-results/test-results.json").write_text(json.dumps(result), encoding="utf-8")
            for host in HOSTS:
                content = {"host": host, "platform": platform, "commit": "abc123", "run_id": "123",
                           "run_attempt": "1", "status": "passed", "version": "1.0.0", "zip": "package.zip", "zip_sha256": "digest",
                           "simulation": {"work_contracts": 25, "skill_contracts": 5, "on_demand_sources": 3,
                                          "discussion_versions": 3, "record_query_anchors": 5,
                                          "record_query_contracts": 7, "standard_json_schema": True,
                                          "independent_skills": ["work", "tooling"],
                                          "host_association_and_scoped_planning": True,
                                          "host_scoped_acceptance_isolation": True,
                                          "host_impact_and_authorization": True,
                                          "host_retire_external_stop": True,
                                          "host_criteria_and_resolved_review": True,
                                          "host_preview_exact_candidate_resume": True,
                                          "host_task_preview_and_log": True,
                                          "host_correction_preview": True,
                                          "public_contract_examples_executed": True,
                                          "actual_success_and_error_wire_contracts_checked": True,
                                          "host_record_repair": {"status": "passed", "observed_cli": ["work record validate: exit 0"],
                                                                 "assertions": ["original bytes unchanged"]},
                                          "host_capability_scenarios": {
                                              f"H{index:02}": {"status": "passed",
                                                               "scripted_turns": ["test input"],
                                                               "observed_cli": [],
                                                               "assertions": ["test assertion"]}
                                              for index in range(1, 11)}}}
                (hosts[platform] / f"{host}-{platform}.json").write_text(json.dumps(content), encoding="utf-8")
        return rust, hosts

    def test_valid_evidence_for_both_platforms_and_hosts(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            validate_evidence(rust, hosts, "abc123", "123", dict.fromkeys(PLATFORMS, "1"), dict.fromkeys(PLATFORMS, "1"))

    def test_nonpassing_rust_test_evidence_is_rejected_even_with_passed_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = rust["windows-x64-msvc"] / ".ci-results/test-results.json"
            original = path.read_text(encoding="utf-8")
            for change in ("skipped", "unknown", "missing_outcome", "ignored_doc", "missing_doc_count"):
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
                        validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)

    def test_missing_new_host_scenario_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            result = json.loads(path.read_text(encoding="utf-8"))
            for key in REQUIRED_EVIDENCE:
                with self.subTest(key=key):
                    broken = {**result, "simulation": {k: v for k, v in result["simulation"].items() if k != key}}
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid"):
                        validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)

    def test_incomplete_query_or_repair_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            original = json.loads(path.read_text(encoding="utf-8"))
            for key, value in (("record_query_anchors", 4), ("record_query_contracts", 6),
                               ("standard_json_schema", False), ("host_preview_exact_candidate_resume", False),
                               ("host_record_repair", {"status": "failed"})):
                with self.subTest(key=key):
                    broken = {**original, "simulation": {**original["simulation"], key: value}}
                    path.write_text(json.dumps(broken), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid"):
                        validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)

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
                        del cases["H03"]
                    elif change == "failed":
                        cases["H03"]["status"] = "failed"
                    else:
                        cases["H03"]["assertions"] = []
                    path.write_text(json.dumps(result), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "invalid"):
                        validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)

    def test_missing_or_mismatched_evidence_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            rust, hosts = self.fixture(Path(directory))
            attempts = dict.fromkeys(PLATFORMS, "1")
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, "different-commit", "123", attempts, attempts)
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, "abc123", "different-run", attempts, attempts)
            with self.assertRaisesRegex(ValueError, "incomplete or failed"):
                validate_evidence(rust, hosts, "abc123", "123", dict.fromkeys(PLATFORMS, "2"), attempts)
            failed_path = hosts["windows-x64-msvc"] / "claude-windows-x64-msvc.json"
            failed = json.loads(failed_path.read_text(encoding="utf-8"))
            failed["status"] = "failed"
            failed_path.write_text(json.dumps(failed), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "invalid"):
                validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)
            failed_path.unlink()
            with self.assertRaisesRegex(ValueError, "incomplete"):
                validate_evidence(rust, hosts, "abc123", "123", attempts, attempts)


if __name__ == "__main__":
    unittest.main()
