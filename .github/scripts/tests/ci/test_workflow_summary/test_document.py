from dataclasses import replace
from datetime import datetime, timezone
from hashlib import sha256
import re
import unittest

from package_validation_results import platform_installer_phases

from .fixtures import run_env

from workflow_summary.context import read_context
from workflow_summary.models.context import WorkflowKind
from workflow_summary.models.diagnostics import Category, Diagnostic
from workflow_summary.models.provenance import EvidenceSource
from workflow_summary.models.summary import Completeness
from workflow_summary.normalization.base import PREFLIGHT, CLI_STEPS
from workflow_summary.normalization.release import PUBLICATION_JOBS
from workflow_summary.normalization.status import measurement, step_result
from workflow_summary.normalization.summary import normalize_summary
from workflow_summary.rendering.document import render_summary
from workflow_summary.rendering.markdown import literal, timed


class WorkflowSummaryDocumentTests(unittest.TestCase):
    generated = datetime(2026, 12, 4, 1, 0, 10, tzinfo=timezone.utc)

    def fixture(self, kind, mutate=None):
        context = read_context(kind, run_env(run_id=42))
        if kind in (WorkflowKind.PR, WorkflowKind.CREDENTIALS):
            context = replace(context, event="pull_request_target" if kind is WorkflowKind.CREDENTIALS else "pull_request",
                              pr_number=7, pr_head_sha="b" * 40, pr_head_branch="feature/example", pr_base_branch="main")
        if kind is WorkflowKind.CREDENTIALS:
            context = replace(context, trusted_sha="c" * 40, credentials_result="failure",
                              credentials_started=self.generated.timestamp() - 9)
        context = replace(context, version_baseline_sha="d" * 40)
        needs = {name: {"result": outcome} for name, outcome in (
            ("base-validation", "success"), ("candidate-validation", "failure"),
            ("verify-published-release", "success"),
        )}
        identity = {"work": "e" * 64, "skill": "f" * 64}

        def record(*steps, seconds=100, conclusion="success"):
            return {"conclusion": conclusion, "started_at": "2026-12-04T00:00:00Z",
                    "completed_at": f"2026-12-04T00:{seconds // 60:02}:{seconds % 60:02}Z",
                    "steps": [{"name": step, "outcome": conclusion, "started_at": "2026-12-04T00:00:00Z",
                               "completed_at": "2026-12-04T00:00:02Z"} for step in steps]}

        jobs = {
            "preflight": record(*(step for _, step in PREFLIGHT)),
            "strict-validation-evidence": record(), "confirm-base-validation": record(),
            "confirm-candidate-validation": record(),
            "validate-candidate": record("Validate candidate version, availability and metadata",
                                         conclusion="failure" if kind is WorkflowKind.PR else "success"),
            **{key: record() for _, key in PUBLICATION_JOBS},
        }
        evidence, sources = {"preflight-python": "3.14.5"}, {}
        for platform, os, role, arch in (
            ("macos-arm64", "macOS", "macos", "ARM64"), ("windows-x64-msvc", "Windows", "windows", "x64"),
        ):
            jobs[f"validate-and-build-cli-{role}"] = record(*(
                step for label, step, _ in CLI_STEPS
                if not (kind is WorkflowKind.PR and role == "macos" and label == "Clippy")
            ), seconds=50)
            jobs[f"build-and-verify-{role}-package"] = record(
                f"Require native {arch} runner", f"Verify {os} installer prerequisites", "Verify batch line endings",
                "Verify validated binary identity", f"Package and verify {os} ZIP", f"Verify {os} release installation",
            )
            jobs[f"verify-{role}-release-package-checksums"] = record(f"Verify {os} package checksums", seconds=1)
            phase = {"status": "passed", "duration_seconds": 0.03}
            recovery = {"status": "passed"} if role == "windows" else {
                "status": "skipped", "reason": "No separate Home volume available."}
            reports = {
                "rust-tests": {"tests": [{"id": "crate::test", "outcome": "passed"}], "test_count": 1,
                               "test_counts": {"passed": 1, "failed": 0, "skipped": 0},
                               "test_ids_sha256": sha256(b"crate::test").hexdigest(),
                               "doc_tests": {"passed": 2, "failed": 0, "ignored": 0},
                               "phases": {"test": phase, "doc": phase},
                               "runner_os": os, "runner_arch": arch, "runner_image": f"{role}-rust", "python_version": "3.14.6",
                               "toolchain": f"1.100.0-{platform}", "rustc": "rustc 1.100.0",
                               "cargo": "cargo 1.100.0", "target": platform},
                "binary-identity": {"sha256": identity}, "binary-simulation": phase,
                "installer-core": {"exit_code": 0, "duration_seconds": 0, "python_version": "3.14.7", "cross_volume_recovery": recovery},
            }
            reports.update({key: {"exit_code": 0, "duration_seconds": 1, "python_version": "3.14.7"}
                            for key in ("downloader-cli-checks", "downloader-interruption-recovery")})
            reports.update({key: {"exit_code": 0, "duration_seconds": 1, "python_version": "3.14.7"}
                            for key in platform_installer_phases(platform)})
            for host in ("codex", "claude"):
                reports.setdefault("package-checksums", {})[f"test-{platform}-{host}.zip"] = "1" * 64
                reports.update({
                    f"package-metadata-{host}": {"tested_environment": {
                        "runner_label": f"{role}-latest", "runner_os": os, "cpu_architecture": arch,
                        "runner_image_name": f"{role}-package", "runner_image_version": "20261204.1",
                        "os_name": os, "os_version": "1.0", "os_build": "100",
                    }},
                    f"installed-host-{host}": {**phase, "zip": f"test-{platform}-{host}.zip",
                                               "zip_sha256": "1" * 64, "binary_sha256": identity},
                    **{f"{name}-{host}": {"exit_code": 0, "duration_seconds": 10, "python_version": "3.14.7"}
                       for name in ("package-build", "package-integrity", "downloader")},
                })
            for key, report in reports.items():
                evidence[platform, key] = report
                zip_name = f"test-{platform}-{key.removeprefix('package-metadata-')}.zip" if key.startswith("package-metadata-") else None
                sources[platform, key] = EvidenceSource("owner/repo", 42, "a" * 40, 1,
                                                        artifact=f"{key}-{platform}-attempt-1", filename=zip_name)
        for key, attempt in (("release-content", 1), ("signed-assets", 1), ("release-verification", 2)):
            sources[key] = EvidenceSource("owner/repo", 42, "a" * 40, attempt, artifact=f"{key}-attempt-{attempt}")
        tag, asset = "v5.1.0", "example-macos-arm64.zip"
        downloaders = ("example.command", "example.bat")
        checks = [{"check": check, "asset": name, "status": "success"}
                  for check, name in (
                      ("published_identity", None), ("signed_manifest_digest", "SHA256SUMS.txt"),
                      ("download", None), ("published_assets", None), ("release", None),
                      ("zip_integrity", asset),
                  )]
        checks.extend({"check": f"download_url_{channel}", "asset": name, "status": "success"}
                      for name in downloaders for channel in ("fixed", "latest"))
        for name in (asset, *downloaders):
            checks.extend([
                {"check": "asset_digest", "asset": name, "status": "success",
                 "expected_sha256": "1" * 64, "actual_sha256": "1" * 64},
                {"check": "attestation", "asset": name, "status": "success"},
                {"check": "release_asset", "asset": name, "status": "success"},
            ])
        evidence.update({
            "release-content": {"tag": tag, "baseline_tag": "v5.0.0", "commits": 0, "sources":
                                dict.fromkeys(("title", "description"), f".github/release-metadata/{tag}.md")},
            "release-state": {"tag_name": tag, "draft": False,
                              "html_url": "https://github.com/owner/repo/releases/tag/v5.1.0"},
            "release-verification": {"tag": tag, "failure_reasons": [], "checks": checks},
        })
        job_sources = {key: EvidenceSource("owner/repo", 42, "a" * 40, 1, job_id=index)
                       for index, key in enumerate(jobs, 100)}
        files = {("baseline", "VERSION"): "5.0.0", ("candidate", "VERSION"): "5.1.0",
                 ("baseline", "workspace-manifest"): '[workspace.package]\nversion = "2.0.0"',
                 ("candidate", "workspace-manifest"): '[workspace.package]\nversion = "2.0.0"',
                 ("candidate", ".github/release-metadata/v5.1.0.md"): "---\ntitle: v5.1.0 — Example\n---\n"}
        if mutate:
            mutate(jobs, evidence)
        return normalize_summary(
            context, self.generated, needs, jobs, job_sources, evidence, sources, version_files=files,
            expected_assets=(asset, *downloaders),
            attempt_record={"id": 42, "run_attempt": 2, "run_started_at": "2026-12-04T01:00:00Z"},
        )

    def test_four_documents_match_section_order_and_applicability(self):
        common = ["Test Statistics", "Execution Duration", "Runner Environment", "Diagnostics"]
        for kind, title, sections, expected in (
            (WorkflowKind.BRANCH, "Branch Validation Summary", ["Base Validation", *common], "Passed"),
            (WorkflowKind.PR, "PR Release Validation Summary", ["Base Validation", "Release Candidate Validation", *common], "Failed"),
            (WorkflowKind.PUBLISH, "Publish Release Summary",
             ["Base Validation", "Release Candidate Validation", "Release Publication", *common], "Passed"),
            (WorkflowKind.CREDENTIALS, "PR Release Credentials Validation Summary",
             ["Credentials Validation", "Execution Duration", "Diagnostics"], "Failed"),
        ):
            with self.subTest(kind=kind):
                text = render_summary(self.fixture(kind))
                self.assertTrue(text.startswith(f"# {title}\n\n**Validation Result: {expected}**"))
                completeness = "Incomplete" if kind is WorkflowKind.PR else "Complete"
                self.assertIn(f"**Summary Completeness: {completeness}**", text)
                self.assertEqual(re.findall(r"^# .*", text, re.M), [f"# {title}"])
                self.assertEqual(re.findall(r"^## (\d+\. .*?)$", text, re.M), [
                    f"{index}. {section}" for index, section in enumerate(["Validation Overview", *sections], 1)])
                self.assertEqual("| Pull Request |" in text, kind in (WorkflowKind.PR, WorkflowKind.CREDENTIALS))
                self.assertEqual("| Trusted Workflow Commit |" in text, kind is WorkflowKind.CREDENTIALS)
                for label in ("Lean Toolchain", "Lean Proofs and Integrity"):
                    if kind is WorkflowKind.CREDENTIALS:
                        self.assertNotIn(label, text)
                    else:
                        self.assertIn(f"| {literal(label)} | Passed |", text)
                self.assertEqual(text.count("<details"), text.count("</details>"))
                for obsolete in ("Cargo Check", "Compile Tests", "CLI Smoke", "Step Details", "Actor"):
                    self.assertNotIn(obsolete, text)

    def test_branch_matrices_provenance_statistics_and_time(self):
        text = render_summary(self.fixture(WorkflowKind.BRANCH))
        for expected in (
            "| Rust Toolchain | 1.100.0-macos-arm64 | 1.100.0-windows-x64-msvc |",
            "| Runner Image | macos-rust | windows-rust |",
            "| Runner Image | macos-package | windows-package |",
            "| Job | macOS | Windows |\n| --- | --- | --- |",
            "#### CLI Phase Duration\n\n| Phase | macOS | Windows |\n| --- | --- | --- |",
            "#### Package and Installer Phase Duration\n\n| Phase | macOS | Windows |\n| --- | --- | --- |",
            "#### Host Phase Duration\n\n| Phase | macOS Codex | macOS Claude | Windows Codex | Windows Claude |"
            "\n| --- | --- | --- | --- | --- |",
            "| macOS Codex | macOS Claude | Windows Codex | Windows Claude |",
            "| Windows Batch Line Endings | Passed |", "Skipped — No separate Home volume available.",
            "| Cross-volume Recovery | Not Executed", "| Not Measured |",
            "| CLI Producer Attempt | 1 (Reused) | 1 (Reused) |", "rust-tests-macos-arm64-attempt-1",
            "Producer → Package → Installed", "| Workspace Test Identity | Matched |", "| Total | 1 | 1 |",
            "| Ignored | 0 | 0 |", "| Elapsed at Summary | ~10s |", "█" * 10 + " ~50s — Attempt 1 (Reused)",
            "█" * 20 + " ~1m 40s — Attempt 1 (Reused)", "<0.1s",
            "| Installer Core | 0s — Attempt 1 (Reused) | 0s — Attempt 1 (Reused) |",
            "<details>\n<summary>Detailed Evidence Provenance", "<details>\n<summary>Detailed Phase Duration",
            "<details>\n<summary>Detailed Runner Environment", "Environmental Exceptions (1)",
        ):
            with self.subTest(expected=expected):
                self.assertIn(expected, text)
        self.assertNotIn("<details open>", text)
        self.assertNotIn("N/A", text)
        self.assertEqual(text.count("| Lean Proofs and Integrity |"), 1)
        self.assertIn("| Installer Core | Passed | Passed |", text)
        self.assertIn("| Cross-volume Recovery | Skipped — No separate Home volume available. | Passed |", text)
        for label in ("macOS UID Lock", "Windows SID Mutex", "Windows Batch Line Endings",
                      "Windows PowerShell 5.1 Batch (Codex, Exit 37 and Success Control)",
                      "Windows PowerShell 5.1 Batch (Claude)"):
            self.assertIn(f"| {literal(label)} | Passed |", text)
            self.assertEqual(text.count(f"| {literal(label)} |"), 2)
        for label in ("Snapshot", "Installer Calls", "Hash Count"):
            self.assertNotIn(label, text)
        for earlier, later in (("CLI Validation", "Package Build"), ("| Package Build |", "| Package Integrity |"),
                               ("| Package Integrity |", "| Downloader E2E |"),
                               ("| Downloader E2E |", "| Installed Host Smoke |")):
            self.assertLess(text.index(earlier), text.index(later))

    def test_missing_installer_phases_cannot_inherit_package_success(self):
        def remove_phases(jobs, evidence):
            for platform in ("macos-arm64", "windows-x64-msvc"):
                for key in ("downloader-cli-checks", "downloader-interruption-recovery",
                            *platform_installer_phases(platform)):
                    del evidence[platform, key]

        data = self.fixture(WorkflowKind.BRANCH, remove_phases)
        self.assertIs(data.completeness, Completeness.INCOMPLETE)
        text = render_summary(data)
        for label in ("Downloader CLI Checks", "Downloader Interruption Recovery"):
            self.assertIn(f"| {label} | Unavailable | Unavailable |", text)
        for label in ("macOS UID Lock", "Windows SID Mutex", "Windows PowerShell 5.1 Batch (Claude)"):
            self.assertIn(f"| {literal(label)} | Unavailable |", text)

    def test_duration_precision_distinguishes_measurement_and_api_timestamps(self):
        context = read_context(WorkflowKind.BRANCH, run_env())
        for seconds, maximum, expected in (
            (0.2, 204, "0.2s"), (0.01, 204, "<0.1s"), (0, 204, "0s"),
            (204, 204, "█" * 20 + " 3m 24s"), (None, 204, "Unavailable"),
        ):
            with self.subTest(seconds=seconds):
                self.assertEqual(timed(context, measurement(seconds), maximum), expected)
        same_time = "2026-12-04T00:00:00Z"
        step = step_result("Formatting", {"steps": [{"name": "fmt", "conclusion": "success",
                          "started_at": same_time, "completed_at": same_time}]}, "fmt")
        self.assertEqual(timed(context, step.duration), "~0s")
        observed = EvidenceSource(context.repository, context.run_id, context.commit, context.attempt,
                                  observed_only=True)
        self.assertEqual(timed(context, measurement(2, observed)), "2s — Attempt 2 (Observed)")

    def test_release_candidate_publication_and_credentials_fields(self):
        pr = render_summary(self.fixture(WorkflowKind.PR))
        self.assertIn("| Project | 5.0.0 | 5.1.0 | Minor |", pr)
        self.assertIn(f"/blob/{'a' * 40}/.github/release-metadata/v5.1.0.md", pr)
        self.assertIn("| Candidate Version, Availability and Metadata | Failed |", pr)
        self.assertIn("| Clippy | Unavailable | Passed |", pr)
        self.assertRegex(pr, r"/actions/runs/42/job/[0-9]+")
        publish = render_summary(self.fixture(WorkflowKind.PUBLISH))
        self.assertIn("| Publication Status | Published |", publish)
        self.assertIn("| Release Content Source | metadata |", publish)
        self.assertIn("| Post-publication Verification | Passed |", publish)
        self.assertIn("| Attestations Verified | 3/3 |", publish)
        self.assertIn("| Asset Digest Matches | 3/3 |", publish)
        self.assertIn("| Downloader URLs Verified | 4/4 |", publish)
        self.assertIn("| Release Content | 1 (Reused) |", publish)
        self.assertIn("<details>\n<summary>Detailed Release Verification", publish)
        credentials = render_summary(self.fixture(WorkflowKind.CREDENTIALS))
        self.assertIn("**Summary Completeness: Complete**", credentials)
        self.assertIn("| Credentials Elapsed at Summary | 9s |", credentials)
        self.assertIn("| Validate Release Credentials | Not Measured |", credentials)
        self.assertNotIn("Job log", credentials)

    def test_untrusted_text_urls_and_credentials_failure_are_safe(self):
        data = self.fixture(WorkflowKind.CREDENTIALS)
        context = replace(data.context, ref="[click](javascript:alert(1)) | <img src=x> @user",
                          pr_head_branch="Authorization: Bearer private-value", pr_base_branch="https://evil.example")
        diagnostics = (Diagnostic(Category.FAILURE, "Release Credentials", "ghp_private_value"),)
        text = render_summary(replace(data, context=context, diagnostics=diagnostics))
        for value in ("[click]", "(javascript:", "<img", "@user", "private-value", "ghp_private_value",
                      "https://evil.example"):
            self.assertNotIn(value, text)
        self.assertIn("&#60;img src=x&#62;", text)
        self.assertIn("Details unavailable", text)
        self.assertEqual(set(re.findall(r"\]\((https?://[^)]+)\)", text)) - {
            f"https://github.com/owner/repo/{path}" for path in ("actions/runs/42", "pull/7",
                                                                "commit/" + "a" * 40, "commit/" + "b" * 40,
                                                                "commit/" + "c" * 40)}, set())
        publish = self.fixture(WorkflowKind.PUBLISH)
        self.assertNotIn("evil.example", render_summary(replace(
            publish, publication=replace(publish.publication, url="https://evil.example"))))

    def test_single_budget_preserves_counts_core_and_sources(self):
        data = self.fixture(WorkflowKind.BRANCH)
        comparison = replace(data.base.consistency[0], only_left=tuple(f"only-{i}-" + "測" * 100 for i in range(4000)))
        extra = tuple(Diagnostic(Category.EVIDENCE, f"Missing item {i}", "Missing Artifact") for i in range(12))
        data = replace(data, diagnostics=(*data.diagnostics, *extra), completeness=Completeness.COMPLETE,
                       base=replace(data.base, consistency=(comparison, *data.base.consistency[1:])))
        budget = 10_000
        text = render_summary(data, budget=budget)
        self.assertLessEqual(len(text.encode("utf-8")), budget)
        self.assertIn("**Summary Completeness: Complete**", text)
        self.assertIn("Strict Evidence Gate: Passed", text)
        self.assertIn("Evidence Issues (12)", text)
        self.assertIn("<details>\n<summary>Detailed Diagnostics", text)
        self.assertIn("4007 records omitted of 4007. [Run 42]", text)
        self.assertEqual(text.count("<details"), text.count("</details>"))

    def test_required_fields_and_durations_change_only_completeness(self):
        platform = "macos-arm64"

        def missing_rust(jobs, evidence):
            evidence[platform, "rust-tests"].pop("cargo")

        def missing_package(jobs, evidence):
            for host in ("codex", "claude"):
                evidence[platform, f"package-metadata-{host}"]["tested_environment"].pop("runner_image_version")

        def conflicting_package(jobs, evidence):
            evidence[platform, "package-metadata-claude"]["tested_environment"]["runner_os"] = "other"

        def missing_job_duration(jobs, evidence):
            jobs["preflight"].pop("completed_at")

        def missing_phase_duration(jobs, evidence):
            evidence[platform, "installer-core"].pop("duration_seconds")

        def missing_lean(jobs, evidence):
            jobs["preflight"]["steps"].pop()

        def failed_lean(jobs, evidence):
            jobs["preflight"]["steps"][-1]["outcome"] = "failure"

        for mutate, scope, reason, absent, retained in (
            (missing_rust, "CLI Runner Environment", "Missing Required Field",
             "| Cargo | Unavailable | cargo 1.100.0 |", "| Rust Compiler | rustc 1.100.0 | rustc 1.100.0 |"),
            (missing_package, "Package Runner Environment", "Missing Required Field",
             "| Image Version | Unavailable | 20261204.1 |", "| Runner Image | macos-package | windows-package |"),
            (conflicting_package, "Package Runner Environment", "Conflicting Evidence",
             "| Runner OS | Unavailable | Windows |", "| Runner Image | macos-package | windows-package |"),
            (missing_job_duration, "Preflight Duration", "Missing Required Field",
             "| Preflight | Unavailable |", "Strict Evidence Gate: Passed"),
            (missing_phase_duration, "Installer Core Duration", "Missing Required Field",
             "| Installer Core | Unavailable |", "| Installer Core | Passed | Passed |"),
            (missing_lean, "Lean Proofs and Integrity", "Missing Step Record",
             "| Lean Proofs and Integrity | Unavailable |", "| Lean Toolchain | Passed |"),
            (failed_lean, "Strict Evidence Validation", "Conflicting Evidence",
             "| Lean Proofs and Integrity | Failed |", "Strict Evidence Gate: Passed"),
        ):
            with self.subTest(scope=scope, reason=reason):
                data = self.fixture(WorkflowKind.BRANCH, mutate)
                self.assertIs(data.completeness, Completeness.INCOMPLETE)
                self.assertTrue(any(item.scope == scope and item.reason == reason and item.category is Category.EVIDENCE
                                    for item in data.diagnostics))
                text = render_summary(data)
                self.assertIn("**Validation Result: Passed**", text)
                self.assertIn("**Summary Completeness: Incomplete**", text)
                self.assertIn(absent, text)
                self.assertIn(retained, text)
        self.assertIs(self.fixture(WorkflowKind.BRANCH).completeness, Completeness.COMPLETE)

    def test_missing_data_expands_only_related_details(self):
        data = self.fixture(WorkflowKind.BRANCH)
        platform = data.base.platforms[0]
        changed = replace(platform, cli_environment=replace(platform.cli_environment, value=(("runner_os", "macOS"),)))
        text = render_summary(replace(data, base=replace(data.base, platforms=(changed, data.base.platforms[1]))))
        self.assertEqual(text.count("<details open>"), 1)
        self.assertIn("<details open>\n<summary>Detailed Runner Environment", text)
        self.assertIn("| Cargo | Unavailable | cargo 1.100.0 |", text)
