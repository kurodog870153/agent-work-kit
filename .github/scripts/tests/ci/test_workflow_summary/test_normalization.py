from dataclasses import replace
from datetime import datetime, timezone
from hashlib import sha256
import unittest

from .fixtures import run_env

from workflow_summary.context import read_context
from workflow_summary.models.context import WorkflowKind
from workflow_summary.models.diagnostics import Category
from workflow_summary.models.provenance import Availability
from workflow_summary.models.release import VersionChange
from workflow_summary.models.summary import ComparisonStatus, Completeness, PublicationStatus, ValidationStatus
from workflow_summary.normalization.base import RECOVERY_SKIP
from workflow_summary.normalization.release import version_change
from workflow_summary.normalization.rust import consistency, statistics
from workflow_summary.normalization.summary import normalize_summary


class WorkflowSummaryNormalizationTests(unittest.TestCase):
    def setUp(self):
        self.env = run_env()
        self.generated = datetime(2026, 12, 4, tzinfo=timezone.utc)
        self.attempt = {"id": 4, "run_attempt": 2, "run_started_at": self.generated.isoformat()}

    def normalize(self, kind, needs=None, jobs=None, evidence=None, *, context=None, **options):
        return normalize_summary(context or read_context(kind, self.env), self.generated, needs or {}, jobs or {},
                                 {}, evidence or {}, {}, attempt_record=options.pop("attempt_record", self.attempt),
                                 **options)

    def test_terminal_success_stays_success_with_missing_or_failed_supporting_rows(self):
        summary = self.normalize(WorkflowKind.BRANCH, {"base-validation": {"result": "success"}},
                                 {"strict-validation-evidence": {"conclusion": "failure"}})
        self.assertIs(summary.outcome.value, ValidationStatus.PASSED)
        self.assertIs(summary.base.strict_gate.status, ValidationStatus.FAILED)
        self.assertIs(summary.completeness, Completeness.INCOMPLETE)
        self.assertEqual(summary.duration.elapsed.value.seconds, 0)
        self.assertIsNone(summary.candidate)
        self.assertIsNone(self.normalize(WorkflowKind.BRANCH).outcome.value)

    def test_credentials_failed_can_be_complete_and_scope_is_fail_fast(self):
        context = replace(read_context(WorkflowKind.CREDENTIALS, self.env), pr_number=2, pr_head_sha="b" * 40,
                          trusted_sha="c" * 40, credentials_result="failure",
                          credentials_started=self.generated.timestamp(), pr_head_branch="feature", pr_base_branch="main")
        summary = self.normalize(WorkflowKind.CREDENTIALS, context=context)
        self.assertIs(summary.outcome.value, ValidationStatus.FAILED)
        self.assertIs(summary.completeness, Completeness.COMPLETE)
        self.assertIsNone(summary.base)
        self.assertEqual(len(summary.overview), 1)
        self.assertEqual(len(summary.credentials.scope), 3)
        self.assertEqual(summary.diagnostics[0].reason, "failed")
        self.assertIs(summary.credentials.result.duration.availability, Availability.NOT_MEASURED)

    def test_old_attempt_timestamp_cannot_feed_current_elapsed(self):
        summary = self.normalize(WorkflowKind.BRANCH, attempt_record={**self.attempt, "run_attempt": 1})
        self.assertIs(summary.duration.elapsed.availability, Availability.UNAVAILABLE)

    def test_platform_steps_hosts_and_phase_observations_remain_separate(self):
        platform = "macos-arm64"
        jobs = {
            "preflight": {"conclusion": "success", "steps": [
                {"name": "Check workflow YAML syntax", "conclusion": "success"},
                {"name": "Check approved workflow actions", "outcome": "failure", "conclusion": "success"},
            ]},
            "validate-and-build-cli-macos": {"conclusion": "success", "steps": [
                {"name": "Run Rust unit and integration tests", "conclusion": "success"},
                {"name": "Simulate Host behaviour with the release binaries", "outcome": "failure"},
            ]},
            "build-and-verify-macos-package": {"conclusion": "failure", "steps": [
                {"name": "Verify macOS release installation", "outcome": "failure"},
            ]},
        }
        evidence = {
            (platform, "rust-tests"): {"phases": {"test": {"status": "failed", "exit_code": 1, "duration_seconds": 0}}},
            (platform, "binary-simulation"): {"status": "passed"},
            (platform, "installer-core"): {"exit_code": 0, "cross_volume_recovery": {
                "status": "skipped", "reason": RECOVERY_SKIP}},
            (platform, "package-build-codex"): {"exit_code": 0},
            (platform, "package-build-claude"): {"exit_code": 1},
            (platform, "installed-host-codex"): {"status": "passed"},
            (platform, "package-metadata-codex"): {"tested_environment": {"runner_os": "macOS"}},
            (platform, "package-metadata-claude"): {"tested_environment": {"runner_os": "disagrees"}},
        }
        summary = self.normalize(WorkflowKind.BRANCH, jobs=jobs, evidence=evidence)
        macos = summary.base.platforms[0]
        self.assertEqual(len(macos.cli), 8)
        self.assertIs(macos.cli[3].status, ValidationStatus.FAILED)
        self.assertEqual(macos.cli[3].duration.value.seconds, 0)
        self.assertEqual(macos.cli[-1].issue, "Conflicting Evidence")
        self.assertIs(macos.cli[-1].status, ValidationStatus.FAILED)
        self.assertIs(summary.base.preflight[1].status, ValidationStatus.FAILED)
        self.assertIs(summary.base.preflight[2].status, ValidationStatus.UNAVAILABLE)
        self.assertEqual(macos.package[2].name, "Binary Identity")
        self.assertIs(macos.hosts[0].status, ValidationStatus.PASSED)
        self.assertIs(macos.hosts[4].status, ValidationStatus.FAILED)
        self.assertIs(macos.hosts[3].status, ValidationStatus.PASSED)
        self.assertIs(macos.installer[2].status, ValidationStatus.FAILED)
        self.assertEqual(macos.installer[1].reason, RECOVERY_SKIP)
        self.assertIsNone(macos.package_environment.value)
        self.assertIn(Category.ENVIRONMENT, {entry.category for entry in summary.diagnostics})
        self.assertIn(Category.CONSISTENCY, {entry.category for entry in summary.diagnostics})

    def test_unapproved_recovery_skip_cannot_be_displayed_as_passed(self):
        raw = {"exit_code": 0, "cross_volume_recovery": {"status": "skipped", "reason": "<raw input>"}}
        summary = self.normalize(WorkflowKind.BRANCH, evidence={("macos-arm64", "installer-core"): raw})
        core, recovery, *_ = summary.base.platforms[0].installer
        self.assertIs(core.status, ValidationStatus.UNAVAILABLE)
        self.assertIs(recovery.status, ValidationStatus.UNAVAILABLE)
        self.assertNotIn("<raw input>", repr(summary.diagnostics))

    def test_installed_host_binary_conflict_cannot_support_passed(self):
        platform = "windows-x64-msvc"
        evidence = {
            (platform, "binary-identity"): {"sha256": {"work": "a" * 64, "skill": "b" * 64}},
            (platform, "installed-host-codex"): {"status": "passed", "binary_sha256": {
                "work": "c" * 64, "skill": "b" * 64,
            }, "zip": "release.zip", "zip_sha256": "d" * 64},
        }
        windows = self.normalize(WorkflowKind.BRANCH, evidence=evidence).base.platforms[1]
        self.assertIs(windows.hosts[3].status, ValidationStatus.UNAVAILABLE)
        self.assertEqual(windows.hosts[3].issue, "Conflicting Evidence")
        self.assertEqual(windows.host_identity[0].zip_sha256, "d" * 64)
        self.assertIsNone(windows.host_identity[0].binary_hashes)

    def test_failed_workspace_records_are_comparable_and_duplicate_ids_rejected(self):
        raw = {"tests": [{"id": "crate::test", "outcome": "failed"}], "test_count": 1,
               "test_counts": {"passed": 0, "failed": 1, "skipped": 0},
               "test_ids_sha256": sha256(b"crate::test").hexdigest(),
               "doc_tests": {"passed": 0, "failed": 1, "ignored": 0}}
        left = statistics(raw, None)
        self.assertEqual(left.workspace.value.failed, 1)
        self.assertEqual(left.doc.value.passed, 0)
        right = statistics({**raw, "doc_tests": {"passed": 1, "failed": 0, "ignored": 0}}, None)
        self.assertEqual([item.status for item in consistency(left, right)],
                         [ComparisonStatus.MATCHED] * 5 + [ComparisonStatus.MISMATCH])
        duplicate = statistics({**raw, "tests": raw["tests"] * 2, "test_count": 2}, None)
        self.assertEqual(duplicate.issue, "Duplicate Evidence")
        self.assertIsNone(duplicate.workspace.value)
        self.assertEqual(duplicate.doc.value.failed, 1)
        partial = statistics({**raw, "doc_tests": None}, None, doc_not_executed=True)
        self.assertEqual(partial.workspace.value.failed, 1)
        self.assertIs(partial.doc.availability, Availability.NOT_EXECUTED)
        self.assertIsNone(partial.issue)
        other = "other::test"
        different_id = statistics({**raw, "tests": [{"id": other, "outcome": "failed"}],
                                   "test_ids_sha256": sha256(other.encode()).hexdigest()}, None)
        identity, count, *_ = consistency(left, different_id)
        self.assertIs(identity.status, ComparisonStatus.MISMATCH)
        self.assertEqual(identity.only_left, ("crate::test",))
        self.assertEqual(identity.only_right, (other,))
        self.assertIs(count.status, ComparisonStatus.MATCHED)

    def test_confirmed_skipped_step_is_distinct_from_missing_job(self):
        summary = self.normalize(WorkflowKind.BRANCH, jobs={"preflight": {"conclusion": "skipped"}})
        self.assertTrue(all(row.status is ValidationStatus.SKIPPED for row in summary.base.preflight))
        self.assertTrue(all(row.duration.availability is Availability.NOT_EXECUTED for row in summary.base.preflight))
        self.assertIs(summary.base.strict_gate.status, ValidationStatus.UNAVAILABLE)

    def test_platform_job_and_step_outcomes_are_independent(self):
        job_id = "validate-and-build-cli-macos"
        for raw, expected in (
            ("success", ValidationStatus.PASSED), ("failure", ValidationStatus.FAILED),
            ("cancelled", ValidationStatus.CANCELLED), ("timed_out", ValidationStatus.TIMED_OUT),
            ("skipped", ValidationStatus.SKIPPED), (None, ValidationStatus.UNAVAILABLE),
        ):
            with self.subTest(raw=raw):
                summary = self.normalize(WorkflowKind.BRANCH, {"base-validation": {"result": "success"}},
                                         jobs={job_id: {"conclusion": raw, "steps": []}})
                macos, windows = summary.base.platforms
                self.assertIs(summary.outcome.value, ValidationStatus.PASSED)
                self.assertIs(macos.jobs[0].status, expected)
                self.assertIs(windows.jobs[0].status, ValidationStatus.UNAVAILABLE)
                self.assertIs(macos.cli[1].status, ValidationStatus.SKIPPED if raw == "skipped"
                              else ValidationStatus.UNAVAILABLE)
                self.assertIs(macos.cli[-1].status, ValidationStatus.SKIPPED if raw == "skipped"
                              else ValidationStatus.UNAVAILABLE)

    def test_installed_failure_and_binary_simulation_use_independent_evidence(self):
        platform = "macos-arm64"
        result = self.normalize(WorkflowKind.BRANCH, evidence={
            (platform, "binary-simulation"): {"status": "passed"},
            (platform, "installed-host-codex"): {"status": "failed", "duration_seconds": 7},
        }).base.platforms[0]
        self.assertIs(result.cli[-1].status, ValidationStatus.PASSED)
        self.assertIs(result.hosts[3].status, ValidationStatus.FAILED)
        self.assertEqual(result.hosts[3].duration.value.seconds, 7)
        self.assertIs(result.hosts[7].status, ValidationStatus.UNAVAILABLE)

    def test_binary_simulation_requires_a_source_validated_report(self):
        platform = "macos-arm64"
        hashes = {"work": "a" * 64, "skill": "b" * 64}
        identity = {"status": "passed", "sha256": hashes, "simulation": {"host_capability_scenarios": {}}}
        key = (platform, "binary-identity")
        # Raw digest/status alone cannot stand in for source-validated evidence.
        result = self.normalize(WorkflowKind.BRANCH, evidence={key: identity}).base.platforms[0]
        self.assertIs(result.cli[-1].status, ValidationStatus.UNAVAILABLE)
        result = self.normalize(WorkflowKind.BRANCH, evidence={
            key: identity, (platform, "binary-simulation"): {"status": "passed"},
        }).base.platforms[0]
        self.assertIs(result.cli[-1].status, ValidationStatus.PASSED)
        self.assertIs(result.cli[-1].duration.availability, Availability.UNAVAILABLE)

    def test_cross_volume_uses_native_core_on_both_platforms(self):
        skipped = {"status": "skipped", "reason": RECOVERY_SKIP}
        summary = self.normalize(WorkflowKind.BRANCH, jobs={
            "build-and-verify-macos-package": {"conclusion": "skipped"},
        }, evidence={("macos-arm64", "installer-core"): {"exit_code": 0, "cross_volume_recovery": skipped}})
        core, recovery, *_ = summary.base.platforms[0].installer
        self.assertEqual(core.issue, "Conflicting Evidence")
        self.assertIs(core.status, ValidationStatus.SKIPPED)
        self.assertIs(recovery.status, ValidationStatus.UNAVAILABLE)
        for platform, index, os_name in (("macos-arm64", 0, "macos"), ("windows-x64-msvc", 1, "windows")):
            for recovery, code, expected_core, expected_recovery in (
                (skipped, 0, ValidationStatus.PASSED, ValidationStatus.SKIPPED),
                ({"status": "passed"}, 0, ValidationStatus.PASSED, ValidationStatus.PASSED),
                (skipped, 1, ValidationStatus.FAILED, ValidationStatus.UNAVAILABLE),
                ({"status": "skipped"}, 0, ValidationStatus.UNAVAILABLE, ValidationStatus.UNAVAILABLE),
            ):
                with self.subTest(platform=platform, recovery=recovery, code=code):
                    result = self.normalize(WorkflowKind.BRANCH, jobs={
                        f"build-and-verify-{os_name}-package": {"conclusion": "success"},
                    }, evidence={(platform, "installer-core"): {
                        "exit_code": code, "cross_volume_recovery": recovery, "duration_seconds": 5,
                    }}).base.platforms[index]
                    core, actual, *_ = result.installer
                    self.assertIs(core.status, expected_core)
                    self.assertIs(actual.status, expected_recovery)
                    self.assertEqual(actual.reason, RECOVERY_SKIP if expected_recovery is ValidationStatus.SKIPPED else None)

    def test_candidate_uses_independent_versions_and_committed_title(self):
        context = replace(read_context(WorkflowKind.PR, self.env), version_baseline_sha="d" * 40)
        files = {("baseline", "VERSION"): "1.2.3", ("candidate", "VERSION"): "2.0.0",
                 ("baseline", "workspace-manifest"): '[workspace.package]\nversion = "1.2.3"',
                 ("candidate", "workspace-manifest"): '[workspace.package]\nversion = "1.2.3"',
                 ("candidate", ".github/release-metadata/v2.0.0.md"): "---\ntitle: v2.0.0 — Candidate change\n---\n"}
        summary = self.normalize(WorkflowKind.PR, {"candidate-validation": {"result": "cancelled"}},
                                 context=context, version_files=files)
        self.assertIs(summary.outcome.value, ValidationStatus.CANCELLED)
        self.assertIs(summary.candidate.project.change, VersionChange.MAJOR)
        self.assertIs(summary.candidate.rust.change, VersionChange.UNCHANGED)
        self.assertEqual(summary.candidate.title, "v2.0.0 — Candidate change")
        self.assertIs(version_change("2.0.0", "2.0.0-rc.1").change, VersionChange.PRERELEASE)

    def test_publication_status_independent_of_failed_verification_and_dynamic_inventory(self):
        tag = "v2.0.0"
        asset = "sample.zip"
        digest = "a" * 64
        report = {"tag": tag, "checks": [
            {"check": "asset_digest", "asset": asset, "expected_sha256": digest,
             "actual_sha256": "b" * 64, "status": "failure", "error": "private fixture"},
            {"check": "attestation", "asset": asset, "status": "success"}],
                  "failure_reasons": ["private fixture"]}
        summary = self.normalize(WorkflowKind.PUBLISH, {"verify-published-release": {"result": "failure"}},
                                 evidence={"release-verification": report, "release-state": {
                                     "tag_name": tag, "draft": False,
                                     "html_url": f"https://github.com/owner/repo/releases/tag/{tag}"}},
                                 expected_assets=(asset, "example.command"))
        publication = summary.publication
        self.assertIs(summary.outcome.value, ValidationStatus.FAILED)
        self.assertIs(publication.status, PublicationStatus.PUBLISHED)
        self.assertEqual(len(publication.jobs), 6)
        self.assertEqual(publication.digest_matches.value.expected, 2)
        self.assertEqual(publication.digest_matches.value.observed, 1)
        self.assertEqual(publication.digest_matches.value.passed, 0)
        self.assertEqual(publication.failure_records.value, 1)
        self.assertNotIn("private fixture", repr(summary))

    def test_release_content_rejects_unbound_metadata_source(self):
        summary = self.normalize(WorkflowKind.PUBLISH, evidence={"release-content": {
            "tag": "v2.0.0", "sources": {"title": ".github/release-metadata/v2.0.0.md",
                                        "description": ".github/release-metadata/v1.0.0.md"},
        }})
        self.assertEqual(summary.publication.sources, ())
        self.assertTrue(any(item.scope == "Release Content Source" and item.reason == "Invalid Evidence"
                            for item in summary.diagnostics))
