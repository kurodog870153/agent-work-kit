from copy import deepcopy
from dataclasses import replace
from datetime import datetime, timezone
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from . import CI_SCRIPTS
from .fixtures import run_env, simulation_payload

from workflow_summary.context import read_context
from workflow_summary.models.context import WorkflowKind
from workflow_summary.models.provenance import Availability, EvidenceSource
from workflow_summary.models.release import VersionChange
from workflow_summary.models.summary import ComparisonStatus, Completeness, PublicationStatus, ValidationStatus
from workflow_summary.normalization.release import normalize_publication
from workflow_summary.normalization.summary import normalize_summary
from workflow_summary.rendering.document import render_summary
from workflow_summary.sources.artifacts import Artifacts, checksum_entries, package_checksums
from workflow_summary.sources.jobs import validation_producer
from workflow_summary.sources.publication import observed_release_verification, release_content, signed_checksums
from workflow_summary.sources.records import Record
from workflow_summary.sources.repository import read_workspace_manifest
from workflow_summary.sources.summary import _platform_evidence, _publication_evidence, collect_summary


class WorkflowSummaryProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.context = read_context(WorkflowKind.PUBLISH, run_env(attempt=3))

    def test_lean_steps_use_verified_job_snapshot_through_rendering(self):
        """Mock only external API/Git I/O; retain collection and attempt resolution."""
        context = replace(self.context, kind=WorkflowKind.BRANCH)
        root = CI_SCRIPTS.parents[2]
        timestamp = {"started_at": "2026-12-04T00:00:00Z", "completed_at": "2026-12-04T00:00:02Z"}
        setup = "Set up pinned Lean toolchain"
        proof = "Verify Lean proofs and integrity"
        current = {
            "id": 30, "name": "validate base / validate base preflight",
            "run_id": context.run_id, "head_sha": context.commit, "run_attempt": 3,
            "conclusion": "success", **timestamp,
            "steps": [{"name": name, "conclusion": "success", **timestamp} for name in (
                "Check workflow YAML syntax", "Check approved workflow actions",
                "Test platform-independent scripts", setup, proof,
            )],
        }
        previous = {**deepcopy(current), "id": 10, "run_attempt": 1}

        def committed_text(context, path, *, baseline=False):
            return Record(data=(root / path).read_text(encoding="utf-8")) if path.startswith(
                ".github/workflows/") else Record(data="6.0.1")

        def pipeline(snapshot, *, latest=None, attempt_records=None, terminal="failure"):
            def response(records):
                return subprocess.CompletedProcess([], 0, json.dumps([{"jobs": records}]).encode())

            def api(command, **kwargs):
                endpoint = command[-1]
                if "filter=latest" in endpoint:
                    records = [snapshot] if latest is None else latest
                else:
                    attempt = int(endpoint.split("/attempts/")[1].split("/")[0])
                    records = (attempt_records or {}).get(attempt, [snapshot] if attempt == 3 else [previous])
                if isinstance(records, Exception):
                    raise records
                return response(records)

            needs = {"base-validation": {"result": terminal, "outputs": {}}}
            with (patch("workflow_summary.sources.jobs.subprocess.run", side_effect=api) as calls,
                  patch("workflow_summary.sources.summary.read_commit_text", side_effect=committed_text),
                  patch("workflow_summary.sources.summary.run_attempt", return_value={
                      "id": context.run_id, "run_attempt": 3, "run_started_at": timestamp["started_at"]})):
                inputs, options = collect_summary(context, needs)
            data = normalize_summary(context, datetime(2026, 12, 4, 0, 1, tzinfo=timezone.utc),
                                     needs, *inputs, **options)
            return data, render_summary(data), calls.call_args_list

        for raw, expected in (
            ("success", ValidationStatus.PASSED), ("failure", ValidationStatus.FAILED),
            ("skipped", ValidationStatus.SKIPPED), ("cancelled", ValidationStatus.CANCELLED),
            ("timed_out", ValidationStatus.TIMED_OUT), ("unknown", ValidationStatus.UNAVAILABLE),
            (None, ValidationStatus.UNAVAILABLE),
        ):
            for name, index in ((setup, 3), (proof, 4)):
                with self.subTest(step=name, result=raw):
                    snapshot = deepcopy(current)
                    snapshot["steps"][index]["conclusion"] = raw
                    data, rendered, _ = pipeline(snapshot)
                    row = data.base.preflight[index]
                    self.assertIs(row.status, expected)
                    self.assertEqual((row.source.run_id, row.source.commit, row.source.attempt, row.source.job_id),
                                     (context.run_id, context.commit, 3, 30))
                    self.assertIn(f"| {row.name} | {expected.value.replace('_', ' ').capitalize()} |", rendered)
                    self.assertIs(data.outcome.value, ValidationStatus.FAILED)
                    self.assertIn("**Validation Result: Failed**", rendered)
                    self.assertIsNone(row.source.artifact)

        for change, issue in (("missing", "Missing Step Record"), ("duplicate", "Duplicate Evidence")):
            snapshot = deepcopy(current)
            if change == "missing":
                snapshot["steps"].pop()
            else:
                snapshot["steps"].append(deepcopy(snapshot["steps"][-1]))
            data, rendered, _ = pipeline(snapshot, terminal="success")
            self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)
            self.assertEqual(data.base.preflight[-1].issue, issue)
            self.assertIn("**Validation Result: Passed**", rendered)
            self.assertIn("**Summary Completeness: Incomplete**", rendered)

        # A whole skipped job proves non-execution, but a successful job with
        # no proof step cannot supply that step's result.
        snapshot = {**current, "conclusion": "skipped", "steps": []}
        data, _, _ = pipeline(snapshot)
        self.assertTrue(all(row.status is ValidationStatus.SKIPPED for row in data.base.preflight))
        self.assertTrue(all(row.duration.availability is Availability.NOT_EXECUTED for row in data.base.preflight))

        # Partial reruns may reuse the same verified job ID from attempt 1.
        data, _, _ = pipeline(previous, attempt_records={3: [], 2: [], 1: [previous]})
        self.assertIs(data.base.preflight[-1].status, ValidationStatus.PASSED)
        self.assertEqual(data.base.preflight[-1].source.attempt, 1)
        snapshot = deepcopy(current)
        snapshot["steps"][-1]["conclusion"] = "failure"
        data, _, _ = pipeline(snapshot)
        self.assertIs(data.base.preflight[-1].status, ValidationStatus.FAILED)
        self.assertEqual(data.base.preflight[-1].source.attempt, 3)
        data, _, _ = pipeline(current, attempt_records={3: OSError("synthetic unavailable")})
        self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)
        self.assertEqual(data.base.preflight[-1].issue, "Unresolved Producer Attempt")

        for field, values in (("head_sha", ("f" * 40, None)), ("run_id", (999, None)),
                              ("run_attempt", (0, 4, "3"))):
            for value in values:
                with self.subTest(field=field, value=value):
                    invalid = {**current, field: value}
                    data, rendered, calls = pipeline(invalid)
                    self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)
                    self.assertIn("**Validation Result: Failed**", rendered)
                    self.assertEqual(len(calls), 1)
        for field in ("head_sha", "run_id"):
            invalid = deepcopy(current)
            del invalid[field]
            data, _, calls = pipeline(invalid)
            self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)
            self.assertEqual(len(calls), 1)
        data, _, _ = pipeline(current, latest=[current, deepcopy(current)])
        self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)
        # Conflicting attempt lookups also must not resurrect an old success.
        data, _, _ = pipeline(current, attempt_records={3: [{**current, "run_attempt": 1}]})
        self.assertIs(data.base.preflight[-1].status, ValidationStatus.UNAVAILABLE)

    def test_workspace_versions_use_only_manifests_from_fixed_commits(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*arguments):
                return subprocess.run(["git", *arguments], cwd=root, check=True,
                                      capture_output=True, text=True).stdout.strip()

            def commit(project, **manifests):
                for folder in ("rust", "cli"):
                    manifest = root / folder / "Cargo.toml"
                    if folder in manifests:
                        manifest.parent.mkdir(exist_ok=True)
                        manifest.write_text(manifests[folder], encoding="utf-8")
                    else:
                        manifest.unlink(missing_ok=True)
                (root / "VERSION").write_text(project, encoding="utf-8")
                git("add", ".")
                git("-c", "user.name=Summary Test", "-c", "user.email=summary@example.invalid",
                    "-c", "commit.gpgsign=false", "commit", "--allow-empty", "-m", "Fixture")
                return git("rev-parse", "HEAD")

            def manifest(version):
                return f'[workspace.package]\nversion = "{version}"\n'

            git("init")
            old = commit("1.1.0", rust=manifest("1.0.0"))
            new = commit("1.2.0", cli=manifest("1.2.0"))
            same = commit("1.3.0", cli=manifest("1.2.0"))
            missing = commit("1.4.0")
            both = commit("1.5.0", rust=manifest("1.0.0"), cli=manifest("1.2.0"))
            invalid_toml = commit("1.6.0", cli="[invalid")
            invalid_version = commit("1.7.0", rust=manifest("1.2.0-01"))
            commit("99.0.0", cli=manifest("99.0.0"))
            (root / "cli/Cargo.toml").write_text(manifest("98.0.0"), encoding="utf-8")

            generated = datetime(2026, 12, 4, tzinfo=timezone.utc)
            cases = (
                (old, new, VersionChange.MINOR, None, None),
                (new, same, VersionChange.UNCHANGED, None, None),
                (missing, new, VersionChange.UNAVAILABLE, "Baseline", "Missing Required Field"),
                (both, new, VersionChange.UNAVAILABLE, "Baseline", "Conflicting Evidence"),
                (invalid_toml, new, VersionChange.UNAVAILABLE, "Baseline", "Invalid Evidence"),
                (invalid_version, new, VersionChange.UNAVAILABLE, "Baseline", "Invalid Evidence"),
                ("f" * 40, new, VersionChange.UNAVAILABLE, "Baseline", "Source Access Failure"),
                (new, old, VersionChange.UNAVAILABLE, "Candidate", "Missing Required Field"),
                (new, missing, VersionChange.UNAVAILABLE, "Candidate", "Missing Required Field"),
                (new, both, VersionChange.UNAVAILABLE, "Candidate", "Conflicting Evidence"),
                (new, invalid_toml, VersionChange.UNAVAILABLE, "Candidate", "Invalid Evidence"),
                (new, "f" * 40, VersionChange.UNAVAILABLE, "Candidate", "Source Access Failure"),
            )
            for baseline, candidate, change, side, reason in cases:
                with self.subTest(baseline=baseline, candidate=candidate):
                    context = replace(self.context, kind=WorkflowKind.PR, repository_root=root,
                                      version_baseline_sha=baseline, commit=candidate)
                    needs = {"candidate-validation": {"result": "failure"}}
                    with (patch("workflow_summary.sources.summary.collect_jobs", return_value={}),
                          patch("workflow_summary.sources.summary.run_attempt", return_value={})):
                        inputs, options = collect_summary(context, needs)
                    result = normalize_summary(context, generated, needs, *inputs, **options)
                    rendered = render_summary(result)
                    self.assertEqual(result.candidate.baseline_commit, baseline)
                    self.assertIs(result.candidate.rust.change, change)
                    self.assertNotIn("98.0.0", rendered)
                    self.assertNotIn("99.0.0", rendered)
                    if side:
                        self.assertIn(f"{side} Rust Workspace Version", rendered)
                        self.assertTrue(any(item.scope == f"{side} Rust Workspace Version" and item.reason == reason
                                            for item in result.diagnostics))
                    else:
                        self.assertEqual(result.candidate.rust.baseline, "1.0.0" if baseline == old else "1.2.0")
                        self.assertEqual(result.candidate.rust.candidate, "1.2.0")

            context = replace(self.context, repository_root=root, version_baseline_sha=new)
            with patch("workflow_summary.sources.repository.read_commit_text",
                       return_value=Record(issue="Source Access Failure")) as read:
                self.assertEqual(read_workspace_manifest(context, baseline=True).issue, "Source Access Failure")
            read.assert_called_once_with(context, "cli/Cargo.toml", baseline=True)

    def test_validation_outputs_select_consumed_attempt_per_platform(self):
        job = {"id": 19, "run_attempt": 3}
        for kind, terminal in ((WorkflowKind.BRANCH, "base-validation"), (WorkflowKind.PR, "candidate-validation"),
                               (WorkflowKind.PUBLISH, "verify-published-release")):
            with self.subTest(kind=kind):
                context = replace(self.context, kind=kind)
                needs = {terminal: {"outputs": {"macos-cli-attempt": "1", "macos-package-attempt": "2",
                                                "windows-package-attempt": "3", "windows-cli-attempt": "4"}}}
                rust = validation_producer(context, needs, job, "macos-arm64", cli=True).value
                package = validation_producer(context, needs, job, "macos-arm64", cli=False).value
                windows = validation_producer(context, needs, job, "windows-x64-msvc", cli=False).value
                self.assertEqual((rust.attempt, package.attempt, windows.attempt), (1, 2, 3))
                self.assertIsNone(rust.job_id)
                self.assertEqual(windows.job_id, 19)
                self.assertIsNone(validation_producer(context, needs, job, "windows-x64-msvc", cli=True).value)
                self.assertIsNone(validation_producer(context, {}, job, "macos-arm64", cli=True).value)
        for kind in (WorkflowKind.PUBLISH, WorkflowKind.CREDENTIALS):
            self.assertIsNone(validation_producer(replace(self.context, kind=kind), {}, job,
                                                 "macos-arm64", cli=True).value)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_platform_collector_recovers_only_verified_observed_evidence(self, run):
        context = replace(self.context, kind=WorkflowKind.BRANCH)
        platform = "macos-arm64"
        names = {
            "tests": f"rust-test-results-{platform}-attempt-1",
            "identity": f"validated-binaries-{platform}-attempt-1",
            "simulation": f"binary-host-simulation-{platform}-attempt-1",
            "package": f"package-validation-{platform}-attempt-1",
        }
        origin = {"commit": context.commit, "run_id": str(context.run_id),
                  "run_attempt": "1", "platform": platform}
        raw_simulation = simulation_payload("binary")
        environment = {"checkout_commit": context.commit, "platform": platform,
                       "target": "aarch64-apple-darwin", "rustc": "rustc", "cargo": "cargo",
                       "runner_os": "macOS", "runner_arch": "ARM64", "runner_image": "macos"}
        identity = {**origin, "producer_attempt": "1", "status": "passed",
                    "target": environment["target"], "environment": environment,
                    "sha256": {"work": "a" * 64, "skill": "b" * 64}, "simulation": raw_simulation}
        report = {**origin, **environment, "python_version": "3.14.5", "phases": {"test": {"status": "failed", "exit_code": 1, "duration_seconds": 1}}}
        phase = {**origin, "phase": "package-build-codex", "exit_code": 0, "duration_seconds": 2}

        def step(name, conclusion="success"):
            return {"name": name, "conclusion": conclusion}

        rust = {"id": 10, "run_attempt": 1, "conclusion": "success", "steps": [
            step("Upload Rust test evidence"), step("Upload Host simulation evidence"),
            step("Upload validated release binaries"), step("Simulate Host behaviour with the release binaries"),
        ]}
        package = {"id": 11, "run_attempt": 1, "conclusion": "failure", "steps": [
            step("Package and verify macOS ZIP", "failure"), step("Upload macOS package validation results"),
            step("Verify macOS release installation", "skipped"), step("Upload macOS Host simulation evidence"),
        ]}
        jobs = {"validate-and-build-cli-macos": rust, "build-and-verify-macos-package": package}
        payloads = {
            names["tests"]: {"test-results.json": report},
            names["identity"]: {"binary-identity.json": identity},
            names["simulation"]: {"binary-host-simulation.json": raw_simulation},
            names["package"]: {"package-build-codex.json": phase},
        }

        def download(command, **kwargs):
            name = command[command.index("--name") + 1]
            if name not in payloads:
                raise subprocess.CalledProcessError(1, command)
            for filename, data in payloads[name].items():
                (Path(command[-1]) / filename).write_text(json.dumps(data), encoding="utf-8")

        def collect(needs, selected_jobs=jobs):
            collected = {}
            run.reset_mock()
            with Artifacts(context) as artifacts:
                _platform_evidence(artifacts, needs, selected_jobs, platform, "1.0.0", collected.__setitem__)
            downloaded = [call.args[0][call.args[0].index("--name") + 1] for call in run.call_args_list]
            self.assertEqual(len(downloaded), len(set(downloaded)))
            return {key[1]: record for key, record in collected.items()}, set(downloaded)

        run.side_effect = download
        consumed = {"base-validation": {"result": "success", "outputs": {"macos-cli-attempt": "1"}}}
        results, downloaded = collect(consumed)
        self.assertEqual(downloaded, {names["tests"], names["identity"], names["simulation"]})
        self.assertEqual(results["binary-simulation"].data, {"status": "passed"})
        self.assertEqual(results["binary-simulation"].source.artifact, names["simulation"])
        self.assertFalse(results["binary-simulation"].source.observed_only)
        for contents, expected, issue in (
            ({}, "passed", None),
            ({"binary-host-simulation.json": {}}, None, "Invalid Evidence"),
            ({"binary-host-simulation.json": {**raw_simulation, "extra": True}}, None, "Conflicting Evidence"),
        ):
            with self.subTest(issue=issue):
                payloads[names["simulation"]] = contents
                result, _ = collect(consumed)
                self.assertEqual((result["binary-simulation"].data or {}).get("status"), expected)
                self.assertEqual(result["binary-simulation"].issue, issue)
                if expected:
                    self.assertEqual(result["binary-simulation"].source.artifact, names["identity"])
        payloads[names["simulation"]] = {"binary-host-simulation.json": raw_simulation}

        failed = {"base-validation": {"result": "failure", "outputs": {}}}
        result, downloaded = collect(failed)
        self.assertEqual(downloaded, set(names.values()))
        self.assertTrue(result["rust-tests"].source.observed_only)
        self.assertTrue(result["binary-simulation"].source.observed_only)
        self.assertEqual(result["package-build-codex"].data, phase)
        self.assertTrue(result["package-build-codex"].source.observed_only)
        self.assertIsNone(result["package-integrity-codex"].data)

        failed_rust = {**rust, "conclusion": "failure", "steps": [
            step("Upload Rust test evidence"), step("Simulate Host behaviour with the release binaries", "skipped"),
            step("Upload Host simulation evidence"), step("Upload validated release binaries", "skipped"),
        ]}
        result, downloaded = collect(failed, {"validate-and-build-cli-macos": failed_rust})
        self.assertEqual(downloaded, {names["tests"]})
        self.assertEqual(result["rust-tests"].data["phases"]["test"]["status"], "failed")
        self.assertIsNone(result["binary-simulation"].data)

        for invalid in (
            {"base-validation": {"result": "success", "outputs": {}}},
            {"base-validation": {"result": "failure", "outputs": {"macos-cli-attempt": "invalid"}}},
        ):
            result, downloaded = collect(invalid, {"validate-and-build-cli-macos": failed_rust})
            self.assertEqual(downloaded, set())
            self.assertEqual(result["rust-tests"].issue, "Unresolved Producer Attempt")
        result, downloaded = collect(failed, {"validate-and-build-cli-macos": {**failed_rust, "run_attempt": None}})
        self.assertEqual(downloaded, set())
        self.assertIsNone(result["rust-tests"].data)

    @patch("workflow_summary.sources.api.read_api")
    def test_publication_state_is_observed_even_without_release_artifacts(self, api):
        context = replace(self.context, attempt=1)
        tag = "v1.0.0"
        url = f"https://github.com/{context.repository}/releases/tag/{tag}"
        release_scripts = str(Path(__file__).resolve().parents[3] / "release")
        for pages, expected, issue in (
            ([[]], PublicationStatus.NOT_PUBLISHED, None),
            ([[{"tag_name": "v0.9.0", "draft": False}], []], PublicationStatus.NOT_PUBLISHED, None),
            (None, PublicationStatus.UNAVAILABLE, "Source Access Failure"),
            ([[{"tag_name": tag}]], PublicationStatus.UNAVAILABLE, "Missing Required Field"),
            ([[{"tag_name": tag, "draft": True}, {"tag_name": tag, "draft": False}]],
             PublicationStatus.UNAVAILABLE, "Duplicate Evidence"),
            ([[{"tag_name": tag, "draft": True, "html_url": url}]], PublicationStatus.DRAFT, None),
            ([[{"tag_name": tag, "draft": False, "html_url": url}]], PublicationStatus.PUBLISHED, None),
        ):
            with self.subTest(expected=expected, pages=pages):
                api.reset_mock()
                api.return_value = pages
                collected = {}
                needs = {"verify-published-release": {"result": "failure", "outputs": {}}}
                with patch.object(sys, "path", [release_scripts, *sys.path]), Artifacts(context) as artifacts:
                    inventory = _publication_evidence(artifacts, needs, {}, "1.0.0", collected.__setitem__)
                api.assert_called_once_with(f"repos/{self.context.repository}/releases?per_page=100",
                                            "--paginate", "--slurp")
                record = collected["release-state"]
                evidence = {key: item.data for key, item in collected.items() if item.data is not None}
                jobs = {"prepare-and-publish-release": {"conclusion": "skipped"},
                        "validate-candidate": {"conclusion": "success", "steps": [
                            {"name": "Validate candidate version, availability and metadata", "conclusion": "success"},
                        ]}}
                publication, _ = normalize_publication(context, jobs, {}, evidence, {}, inventory, candidate_tag=tag)
                self.assertIs(publication.status, expected)
                if expected is PublicationStatus.NOT_PUBLISHED:
                    self.assertEqual(record.data, {"tag_name": tag, "listed": False})
                    self.assertIsNone(publication.tag)
                    self.assertIsNone(publication.url)
                elif expected is PublicationStatus.UNAVAILABLE:
                    self.assertEqual(record.issue, issue)
                    self.assertIsNone(publication.url)
                else:
                    self.assertEqual(publication.url, url)

        # A report can declare the candidate tag even when Tag Creation and
        # downloaded-asset verification were explicitly skipped.
        jobs = {"create-release-tag": {"conclusion": "skipped"},
                "validate-candidate": {"conclusion": "success", "steps": [
                    {"name": "Validate candidate version, availability and metadata", "conclusion": "success"},
                ]},
                "prepare-and-publish-release": {"conclusion": "skipped"},
                "verify-published-release": {"conclusion": "failure", "steps": [
                    {"name": "Verify downloaded published assets", "conclusion": "skipped"},
                ]}}
        evidence = {"release-state": {"tag_name": tag, "listed": False},
                    "release-verification": {"tag": tag, "stages": {"post_publish_verify": "skipped"},
                                             "checks": [], "failure_reasons": ["not executed"]}}
        publication, problems = normalize_publication(context, jobs, {}, evidence, {}, ("sample.zip",),
                                                      candidate_tag=tag)
        self.assertIs(publication.status, PublicationStatus.NOT_PUBLISHED)
        self.assertIsNone(publication.tag)
        self.assertIs(publication.assets[0].digest, ComparisonStatus.NOT_EXECUTED)
        self.assertIs(publication.assets[0].attestation.status, ValidationStatus.SKIPPED)
        self.assertIs(publication.digest_matches.availability, Availability.NOT_EXECUTED)
        self.assertEqual(problems, [])
        for attempt, draft, publish, expected in (
            (1, "success", "skipped", PublicationStatus.DRAFT),
            (1, "failure", "skipped", PublicationStatus.UNAVAILABLE),
            (1, "success", "failure", PublicationStatus.UNAVAILABLE),
            (1, "success", "success", PublicationStatus.UNAVAILABLE),
            (2, "skipped", "skipped", PublicationStatus.UNAVAILABLE),
        ):
            with self.subTest(attempt=attempt, draft=draft, publish=publish):
                candidate_jobs = {**jobs, "prepare-and-publish-release": {"conclusion": "failure", "steps": [
                    {"name": "Create draft with all assets", "conclusion": draft},
                    {"name": "Publish verified draft", "conclusion": publish},
                ]}}
                actual, _ = normalize_publication(replace(context, attempt=attempt), candidate_jobs, {}, evidence,
                                                 {}, ("sample.zip",), candidate_tag=tag)
                self.assertIs(actual.status, expected)
                self.assertIsNone(actual.url)
        evidence["release-verification"]["stages"]["post_publish_verify"] = "success"
        publication, problems = normalize_publication(context, jobs, {}, evidence, {}, ("sample.zip",),
                                                      candidate_tag=tag)
        self.assertIs(publication.assets[0].digest, ComparisonStatus.UNAVAILABLE)
        self.assertTrue(any(problem.reason == "Conflicting Evidence" for problem in problems))

    def test_full_pipeline_preserves_identity_and_failure_boundaries(self):
        """Use the production Collector, normalized model and final Markdown for each case."""
        context = replace(self.context, kind=WorkflowKind.BRANCH)
        platform = "macos-arm64"
        target = "aarch64-apple-darwin"
        version = "1.0.0"
        hashes = {"work": "a" * 64, "skill": "b" * 64}
        origin = {"commit": context.commit, "run_id": str(context.run_id),
                  "run_attempt": "1", "platform": platform}
        environment = {"checkout_commit": context.commit, "platform": platform, "target": target,
                       "rustc": "rustc", "cargo": "cargo", "runner_os": "macOS",
                       "runner_arch": "ARM64", "runner_image": "macos", "toolchain": "stable"}
        binary = {**origin, "target": target, "producer_attempt": "1", "status": "passed",
                  "environment": environment, "sha256": hashes, "simulation": simulation_payload("binary")}
        phase = {"status": "passed", "exit_code": 0, "duration_seconds": 1}
        report = {**origin, **environment, "python_version": "3.14.5", "phases": {"test": phase, "doc": phase},
                  "tests": [{"id": "crate::test", "outcome": "passed"}], "test_count": 1,
                  "test_counts": {"passed": 1, "failed": 0, "skipped": 0},
                  "test_ids_sha256": sha256(b"crate::test").hexdigest(),
                  "doc_tests": {"passed": 1, "failed": 0, "ignored": 0}}
        zip_names = {host: f"agent-work-kit-v{version}-{host}-{platform}.zip" for host in ("codex", "claude")}
        manifest = "".join(f"{'c' * 64}  {name}\n" for name in zip_names.values()).encode()
        package_env = {"runner_label": "macos-latest", "runner_os": "macOS", "cpu_architecture": "ARM64",
                       "runner_image_name": "macos", "runner_image_version": "1", "os_name": "macOS",
                       "os_version": "1", "os_build": "1"}
        package_records = {"installer-core.json": {**origin, "phase": "installer-core", "exit_code": 0,
                                                    "duration_seconds": 1, "python_version": "3.14.6",
                                                    "cross_volume_recovery": {"status": "passed"}}}
        installed = {}
        metadata = {}
        for host, name in zip_names.items():
            installed[f"{host}-{platform}.json"] = {
                **origin, **phase, "host": host, "version": version, "producer_attempt": "1",
                "binary_sha256": hashes, "zip": name, "zip_sha256": "c" * 64,
                "simulation": simulation_payload("installed", hashes),
            }
            metadata[name] = {"commit": context.commit, "host": host, "target": target, "version": version,
                              "tag": f"v{version}", "tested_environment": package_env}
            for key in ("package-build", "package-integrity", "downloader"):
                name = f"{key}-{host}"
                package_records[f"{name}.json"] = {**origin, "phase": name, "exit_code": 0,
                                                   "duration_seconds": 1, "python_version": "3.14.6"}
        for name, seconds in (("downloader-cli-checks", 3), ("downloader-interruption-recovery", 5)):
            package_records[f"{name}.json"] = {**origin, "phase": name, "exit_code": 0,
                                                "duration_seconds": seconds, "python_version": "3.14.6"}
        payloads = {
            f"rust-test-results-{platform}-attempt-1": {"test-results.json": report},
            f"validated-binaries-{platform}-attempt-1": {"binary-identity.json": binary},
            f"binary-host-simulation-{platform}-attempt-1": {"binary-host-simulation.json": binary["simulation"]},
            f"package-validation-{platform}-attempt-1": package_records,
            f"validated-packages-{platform}-attempt-1": metadata,
            f"checksums-validated-packages-{platform}-attempt-1": {"SHA256SUMS.txt": manifest},
            f"installed-host-simulation-{platform}-attempt-1": installed,
        }
        rust_name, package_name, checksum_name = ("validate and build cli (macOS)", "build macOS package", "verify macOS checksums")
        timestamp = {"started_at": "2026-12-04T00:00:00Z", "completed_at": "2026-12-04T00:00:02Z"}

        def job(index, steps, result="success"):
            return {"id": index, "run_attempt": 1, "conclusion": result, **timestamp,
                    "steps": [{"name": name, "conclusion": result, **timestamp} for name in steps]}

        jobs = {
            rust_name: job(10, ("Verify checkout preserves repository line endings", "Check Rust formatting",
                                "Check Rust lints", "Run Rust unit and integration tests", "Run Rust doc tests",
                                "Report and enforce Rust test results", "Build Work and Skill release binaries",
                                "Simulate Host behaviour with the release binaries", "Record runner environment")),
            package_name: job(11, ("Require native ARM64 runner", "Verify macOS installer prerequisites",
                                   "Verify validated binary identity", "Package and verify macOS ZIP",
                                   "Verify macOS release installation")),
            checksum_name: job(12, ("Verify macOS package checksums",)),
            "validate base preflight": job(13, ("Record preflight Python runtime",)),
        }
        needs = {"base-validation": {"result": "failure", "outputs": {
            "macos-cli-attempt": "1", "macos-package-attempt": "1",
            "preflight-python": json.dumps({
                "commit": context.commit, "run_id": str(context.run_id),
                "run_attempt": "1", "python_version": "3.14.4",
            }),
        }}}
        root = CI_SCRIPTS.parents[2]
        generated = datetime(2026, 12, 4, 0, 1, tzinfo=timezone.utc)

        def committed_text(context, path, *, baseline=False):
            if path.startswith(".github/workflows/"):
                return Record(data=(root / path).read_text(encoding="utf-8"))
            if path == "VERSION":
                return Record(data=version)
            return Record()

        def pipeline(change=None, *, copied_jobs=False):
            records, snapshot = deepcopy(payloads), deepcopy(jobs)
            if change:
                change(records, snapshot)
            downloaded = []

            def download(command, **kwargs):
                name = command[command.index("--name") + 1]
                downloaded.append(name)
                for filename, value in records[name].items():
                    path = Path(command[-1]) / filename
                    if filename.endswith(".zip"):
                        with ZipFile(path, "w") as archive:
                            archive.writestr("release-info.json", json.dumps(value))
                    elif isinstance(value, bytes):
                        path.write_bytes(value)
                    else:
                        path.write_text(json.dumps(value), encoding="utf-8")

            def fetch_jobs(command, **kwargs):
                if command[1] != "api":
                    return download(command, **kwargs)
                endpoint = command[-1]
                attempt = (int(endpoint.split("/attempts/")[1].split("/")[0])
                           if "/attempts/" in endpoint else None)
                jobs = [
                    {"name": name, "run_id": context.run_id, "head_sha": context.commit,
                     **{key: value for key, value in job.items() if key != "run_attempt"}}
                    for name, job in snapshot.items()
                    if attempt is None or (job["run_attempt"] is not None and job["run_attempt"] <= attempt)
                ]
                if copied_jobs:
                    for job in jobs:
                        job.update(status="completed", created_at="2026-12-03T23:59:00Z")
                        job["run_attempt"] = attempt or context.attempt
                        if job["run_attempt"] > 1:
                            job["id"] += job["run_attempt"] * 1000
                            job["created_at"] = "2026-12-04T00:02:00Z"
                return subprocess.CompletedProcess([], 0, json.dumps([{"jobs": jobs}]).encode())

            with (patch("workflow_summary.sources.jobs.subprocess.run", side_effect=fetch_jobs),
                  patch("workflow_summary.sources.summary.read_commit_text", side_effect=committed_text),
                  patch("workflow_summary.sources.summary.run_attempt", return_value={
                      "id": context.run_id, "run_attempt": context.attempt, "run_started_at": timestamp["started_at"]})):
                inputs, options = collect_summary(context, needs)
            self.assertEqual(len(downloaded), len(set(downloaded)))
            data = normalize_summary(context, generated, needs, *inputs, **options)
            return data, render_summary(data)

        data, markdown = pipeline()
        self.assertEqual(data.base.preflight_python.value, "3.14.4")
        self.assertEqual(data.base.preflight_python.source.attempt, 1)
        self.assertIn("| Preflight | 3.14.4 |", markdown)
        self.assertIn("| Python Version | 3.14.5 | Unavailable |", markdown)
        self.assertIn("| macOS Package | 3.14.6 |", markdown)
        for label, seconds in (("Downloader CLI Checks", 3), ("Downloader Interruption Recovery", 5)):
            row = next(row for row in data.base.platforms[0].package if row.name == label)
            self.assertEqual(row.duration.value.seconds, seconds)
            self.assertEqual(row.source.attempt, 1)
            self.assertIn(f"| {label} |", markdown)
        for index, label in ((3, "Workspace Tests"), (4, "Doc Tests")):
            row = data.base.platforms[0].cli[index]
            self.assertIs(row.status, ValidationStatus.PASSED)
            self.assertEqual(row.source.attempt, 1)
            self.assertIn(f"| {label} | Passed | Unavailable |", markdown)

        copied, rendered = pipeline(copied_jobs=True)
        self.assertEqual(copied.base.preflight_python.source.attempt, 1)
        for index, label in ((3, "Workspace Tests"), (4, "Doc Tests")):
            self.assertEqual(copied.base.platforms[0].cli[index].source.attempt, 1)
            self.assertIn(f"| {label} | Passed | Unavailable |", rendered)

        def versions_conflict(records, snapshot):
            records[f"package-validation-{platform}-attempt-1"]["downloader-codex.json"]["python_version"] = "3.14.8"
            snapshot["validate base preflight"]["run_attempt"] = 2

        invalid, rendered = pipeline(versions_conflict)
        self.assertIn("| Preflight | Unavailable |", rendered)
        self.assertIn("| macOS Package | Unavailable |", rendered)
        self.assertIn("| Python Version | 3.14.5 | Unavailable |", rendered)
        self.assertTrue(any(item.reason == "Identity Mismatch" for item in invalid.diagnostics))
        self.assertTrue(any(item.reason == "Conflicting Evidence" for item in invalid.diagnostics))

        self.assertIs(data.base.platforms[0].host_identity[0].chain, ComparisonStatus.MATCHED)
        self.assertIn(f"| macOS Codex | {zip_names['codex']} | {chr(96)}{'c' * 64}{chr(96)} | Matched |", markdown)
        self.assertIn(f"checksums-validated-packages-{platform}-attempt-1", markdown)
        self.assertIn("**Validation Result: Failed**", markdown)

        for key, field, wrong in (("rust-test-results", "checkout_commit", "f" * 40),
                                   ("rust-test-results", "target", "wrong-target"),
                                   ("validated-binaries", "target", "wrong-target")):
            with self.subTest(field=field, record=key):
                def invalid_identity(records, snapshot):
                    entries = records[f"{key}-{platform}-attempt-1"]
                    next(iter(entries.values()))[field] = wrong
                result, rendered = pipeline(invalid_identity)
                self.assertIs(result.completeness, Completeness.INCOMPLETE)
                self.assertTrue(any(item.reason == "Identity Mismatch" for item in result.diagnostics))
                self.assertIn("**Summary Completeness: Incomplete**", rendered)
                macos = result.base.platforms[0]
                if key == "rust-test-results":
                    self.assertIs(macos.statistics.workspace.availability, Availability.UNAVAILABLE)
                else:
                    self.assertIs(macos.host_identity[0].chain, ComparisonStatus.UNAVAILABLE)

        for field, value in (("zip", zip_names["claude"]), ("zip_sha256", "d" * 64)):
            with self.subTest(field=field):
                def wrong_zip(records, snapshot):
                    records[f"installed-host-simulation-{platform}-attempt-1"][f"codex-{platform}.json"][field] = value
                result, rendered = pipeline(wrong_zip)
                macos = result.base.platforms[0]
                self.assertIs(macos.host_identity[0].chain, ComparisonStatus.MISMATCH)
                self.assertIs(macos.host_identity[1].chain, ComparisonStatus.MATCHED)
                self.assertIs(macos.hosts[3].status, ValidationStatus.UNAVAILABLE)
                self.assertIn("| Mismatch |", rendered)

        def unresolved(records, snapshot):
            for key in (rust_name, package_name):
                snapshot[key]["run_attempt"] = None
                snapshot[key]["conclusion"] = "failure"
            snapshot[rust_name]["steps"][2]["outcome"] = "failure"

        result, rendered = pipeline(unresolved)
        macos = result.base.platforms[0]
        self.assertIs(macos.cli[2].status, ValidationStatus.FAILED)
        self.assertIs(macos.cli[3].status, ValidationStatus.UNAVAILABLE)
        self.assertIs(macos.jobs[0].duration.availability, Availability.UNAVAILABLE)
        self.assertIs(macos.hosts[0].status, ValidationStatus.UNAVAILABLE)
        self.assertTrue(any(item.reason == "Unresolved Producer Attempt" for item in result.diagnostics))
        self.assertIn("**Validation Result: Failed**", rendered)

        def cancelled(records, snapshot):
            snapshot[package_name]["steps"][-2]["outcome"] = "cancelled"
            records[f"package-validation-{platform}-attempt-1"].pop("package-build-claude.json")

        result, rendered = pipeline(cancelled)
        macos = result.base.platforms[0]
        self.assertIs(macos.hosts[0].status, ValidationStatus.PASSED)
        self.assertIs(macos.hosts[4].status, ValidationStatus.UNAVAILABLE)
        self.assertIs(macos.hosts[4].duration.availability, Availability.UNAVAILABLE)
        self.assertIn("| Package Build | Passed | Unavailable |", rendered)

    def test_publish_pipeline_distinguishes_skipped_sources_and_unknown_release(self):
        context = replace(self.context, attempt=1, version_baseline_sha="b" * 40)
        version, tag = "1.0.0", "v1.0.0"
        root = CI_SCRIPTS.parents[2]
        timestamp = {"started_at": "2026-12-04T00:00:00Z", "completed_at": "2026-12-04T00:00:02Z"}
        generated = datetime(2026, 12, 4, 0, 1, tzinfo=timezone.utc)
        url = f"https://github.com/{context.repository}/releases/tag/{tag}"

        def job(index, conclusion, steps=()):
            return {"id": index, "run_attempt": 1, "conclusion": conclusion, **timestamp,
                    "steps": [{"name": name, "outcome": state, **timestamp} for name, state in steps]}

        jobs = {
            "validate base preflight": job(1, "failure", (
                ("Check workflow YAML syntax", "failure"), ("Record preflight Python runtime", "skipped"),
                ("Check approved workflow actions", "skipped"),
                ("Test platform-independent scripts", "skipped"),
                ("Set up pinned Lean toolchain", "skipped"),
                ("Verify Lean proofs and integrity", "skipped"))),
            "validate and build cli (macOS)": job(2, "skipped"),
            "validate and build cli (Windows)": job(3, "skipped"),
            "build macOS package": job(4, "skipped"),
            "build Windows package": job(5, "skipped"),
            "verify macOS checksums": job(6, "skipped"),
            "verify Windows checksums": job(7, "skipped"),
            "strict validation evidence": job(8, "skipped"),
            "confirm base validation": job(9, "failure"),
            "validate release candidate": job(10, "skipped"),
            "confirm candidate validation": job(11, "failure"),
            "prepare release content before tag": job(12, "skipped"),
            "create release tag": job(13, "skipped"),
            "validate release publication": job(14, "skipped"),
            "verify and attest release assets": job(15, "skipped"),
            "prepare and publish release": job(16, "skipped"),
            "verify published release": job(17, "failure", (
                ("Verify downloaded published assets", "skipped"),
                ("Write release verification report", "failure"), ("Upload verification report", "success"))),
        }
        release_scripts = str(CI_SCRIPTS.parent / "release")
        with patch.object(sys, "path", [release_scripts, *sys.path]):
            from release_publication_checks import expected_assets
            assets = expected_assets(version)
        report = {"commit": context.commit, "version": version, "tag": tag,
                  "run_url": f"https://github.com/{context.repository}/actions/runs/{context.run_id}",
                  "assets": [{"name": name, "expected_sha256": None, "actual_sha256": None}
                             for name in assets], "checks": [], "stages": {"post_publish_verify": "skipped"},
                  "failure_reasons": ["validate: skipped", "publish: skipped"]}
        needs = {"verify-published-release": {"result": "failure", "outputs": {
            "verification-artifact-key": context.commit,
        }}}

        def committed_text(context, path, *, baseline=False):
            if path.startswith(".github/workflows/"):
                return Record(data=(root / path).read_text(encoding="utf-8"))
            if path == "VERSION":
                return Record(data="0.9.0" if baseline else version)
            return Record(data=f"---\ntitle: {tag} — Example\n---\n")

        def pipeline(pages, *, failures=None, invalid_content=False, candidate_failed=False, skipped_report=False):
            snapshot, payload, terminal = deepcopy(jobs), deepcopy(report), deepcopy(needs)
            if candidate_failed:
                snapshot["validate release candidate"] = job(10, "failure", (
                    ("Validate candidate version, availability and metadata", "failure"),))
            if skipped_report:
                snapshot["verify published release"] = job(17, "skipped")
                terminal["verify-published-release"] = {"result": "skipped", "outputs": {}}
            if failures is not None:
                payload["failure_reasons"] = failures
            if invalid_content:
                snapshot["prepare release content before tag"] = job(12, "success")
                terminal["verify-published-release"]["outputs"].update(
                    {"version": version, "tag": tag, "release-content-artifact-attempt": "1"})
            downloaded = []

            def download(command, **kwargs):
                name = command[command.index("--name") + 1]
                downloaded.append(name)
                if name.startswith("release-verification-"):
                    filename, data = "release-verification.json", payload
                elif name == "validated-release-content-attempt-1":
                    filename, data = "release-content.json", {
                        "sha": context.commit, "tag": tag,
                        "sources": dict.fromkeys(("title", "description"), f".github/release-metadata/{tag}.md"),
                    }
                else:
                    raise AssertionError(f"Unexpected artifact {name}")
                (Path(command[-1]) / filename).write_text(json.dumps(data), encoding="utf-8")

            with (patch.object(sys, "path", [release_scripts, *sys.path]),
                  patch("workflow_summary.sources.summary.collect_jobs", return_value=snapshot),
                  patch("workflow_summary.sources.summary.read_commit_text", side_effect=committed_text),
                  patch("workflow_summary.sources.summary.read_workspace_manifest",
                        return_value=Record(data='[workspace.package]\nversion = "1.0.0"')),
                  patch("workflow_summary.sources.summary.run_attempt", return_value={
                      "id": context.run_id, "run_attempt": 1, "run_started_at": timestamp["started_at"]}),
                  patch("workflow_summary.sources.api.read_api", return_value=pages),
                  patch("workflow_summary.sources.artifacts.subprocess.run", side_effect=download)):
                inputs, options = collect_summary(context, terminal)
            self.assertEqual(len(downloaded), len(set(downloaded)))
            result = normalize_summary(context, generated, terminal, *inputs, **options)
            return result, render_summary(result)

        visible_draft = [[{"tag_name": tag, "draft": True, "html_url": url}]]
        result, text = pipeline(visible_draft)
        self.assertIs(result.publication.status, PublicationStatus.DRAFT)
        self.assertIs(result.completeness, Completeness.COMPLETE)
        self.assertIn("**Validation Result: Failed**", text)
        self.assertIn("**Summary Completeness: Complete**", text)
        self.assertIn("| Published Release Baseline | Not Executed |", text)
        self.assertIn("| Asset Digest Matches | Not Executed |", text)
        self.assertNotIn("Evidence Issues (", text)
        result, text = pipeline([[]], candidate_failed=True)
        self.assertIs(result.publication.status, PublicationStatus.UNAVAILABLE)
        self.assertIn("| Publication Status | Unavailable |", text)
        self.assertIs(result.completeness, Completeness.INCOMPLETE)

        result, text = pipeline(visible_draft, skipped_report=True)
        self.assertIs(result.publication.failure_records.availability, Availability.NOT_EXECUTED)
        self.assertIn("| Failure Records | Not Executed |", text)
        self.assertIs(result.completeness, Completeness.COMPLETE)

        for failures, reason in ((["same", "same"], "Duplicate Evidence"), ([{}], "Invalid Evidence"), ([""], "Invalid Evidence")):
            with self.subTest(failure_records=reason):
                result, text = pipeline(visible_draft, failures=failures)
                self.assertIs(result.publication.failure_records.availability, Availability.UNAVAILABLE)
                self.assertTrue(any(item.scope == "Failure Records" and item.reason == reason for item in result.diagnostics))
                self.assertIn("| Failure Records | Unavailable |", text)
        result, text = pipeline(visible_draft, invalid_content=True)
        self.assertTrue({"Published Release Baseline", "Included Commits"}.issubset(
            {item.scope for item in result.diagnostics if item.reason == "Missing Required Field"}))
        self.assertIs(result.completeness, Completeness.INCOMPLETE)
        self.assertIn("| Included Commits | Unavailable |", text)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_signed_manifest_binds_original_attempts_and_checksums(self, run):
        platforms = ("macos-arm64", "windows-x64-msvc")
        originals = {platform: {f"agent-work-kit-v1.0.0-{host}-{platform}.zip": "a" * 64
                                for host in ("claude", "codex")} for platform in platforms}
        downloaders = {f"install-agent-work-kit-from-github-release.{ext}": "b" * 64
                       for ext in ("bat", "command")}
        signed = {**originals[platforms[0]], **originals[platforms[1]], **downloaders}

        def manifest(entries):
            return "".join(f"{digest}  {name}\n" for name, digest in entries.items()).encode("ascii")

        artifacts_by_name = {
            "signed-release-assets-attempt-2": manifest(signed),
            "checksums-validated-packages-macos-arm64-attempt-1": manifest(originals[platforms[0]]),
            "checksums-validated-packages-windows-x64-msvc-attempt-2": manifest(originals[platforms[1]]),
        }
        outputs = {"artifact-attempt": "2", "version": "1.0.0", "tag": "v1.0.0",
                   "manifest_sha256": sha256(manifest(signed)).hexdigest()}
        outputs.update({"macos-package-attempt": "1", "windows-package-attempt": "2",
                        "macos-cli-attempt": "1", "windows-cli-attempt": "1",
                        "release-content-artifact-attempt": "1", "verification-artifact-key": "v1.0.0"})
        expected_assets = set(signed) | {"SHA256SUMS.txt"}
        signed_digests = {**signed, "SHA256SUMS.txt": outputs["manifest_sha256"]}

        def download(command, **kwargs):
            name = command[command.index("--name") + 1]
            (Path(command[-1]) / "SHA256SUMS.txt").write_bytes(artifacts_by_name[name])

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            # Base and Publish share the same cached parsed original manifest.
            source = EvidenceSource(self.context.repository, self.context.run_id, self.context.commit, 1,
                                    platform=platforms[0])
            with patch("workflow_summary.sources.artifacts.checksum_entries", wraps=checksum_entries) as parse:
                original = package_checksums(artifacts, source, set(originals[platforms[0]]))
                self.assertEqual(original.data, originals[platforms[0]])
                selected = signed_checksums(artifacts, {"id": 9, "run_attempt": 3}, outputs, "1.0.0", expected_assets)
                self.assertEqual(parse.call_count, 3)
            self.assertEqual(selected.data, signed_digests)
            self.assertEqual(selected.source.artifact, "signed-release-assets-attempt-2")
            self.assertEqual(selected.source.attempt, 2)
            self.assertIsNone(selected.source.job_id)
            for overrides, reason in (
                ({"manifest_sha256": "f" * 64}, "Identity Mismatch"),
                ({"artifact-attempt": "4"}, "Unresolved Producer Attempt"),
                ({"macos-package-attempt": None}, "Unresolved Producer Attempt"),
                ({"tag": "v2.0.0"}, "Identity Mismatch"),
                ({"version": "2.0.0"}, "Identity Mismatch"),
                ({"artifact-attempt": ""}, "Missing Required Field"),
            ):
                with self.subTest(overrides=overrides):
                    self.assertEqual(signed_checksums(artifacts, None, {**outputs, **overrides},
                                                      "1.0.0", expected_assets).issue, reason)
            self.assertEqual(run.call_count, 3)

        # Exercise the production collector with the real release asset contract.
        content = {"sha": self.context.commit, "tag": "v1.0.0"}
        report = {"commit": self.context.commit, "version": "1.0.0", "tag": "v1.0.0",
                  "run_url": "https://github.com/owner/repo/actions/runs/4",
                  "assets": [{"name": name, "expected_sha256": digest}
                             for name, digest in signed_digests.items()],
                  "checks": [{"check": "asset_digest", "asset": name, "expected_sha256": digest,
                              "actual_sha256": digest, "status": "success"}
                             for name, digest in signed_digests.items()]}
        records = {"validated-release-content-attempt-1": ("release-content.json", content),
                   "release-verification-v1.0.0-attempt-3": ("release-verification.json", report)}

        def download_publication(command, **kwargs):
            name = command[command.index("--name") + 1]
            if name in records:
                filename, payload = records[name]
                (Path(command[-1]) / filename).write_text(json.dumps(payload), encoding="utf-8")
            else:
                download(command, **kwargs)

        run.side_effect = download_publication
        needs = {"verify-published-release": {"outputs": outputs}}
        jobs = {"prepare-release-content": {"id": 8, "run_attempt": 3},
                "verify-and-attest-release-assets": {"id": 9, "run_attempt": 3},
                "verify-published-release": {"id": 10, "run_attempt": 3}}
        release_scripts = str(Path(__file__).resolve().parents[3] / "release")
        with patch.object(sys, "path", [release_scripts, *sys.path]), \
                patch("workflow_summary.sources.summary.release_state", return_value=Record(data={"tag_name": "v1.0.0"})):
            run.reset_mock()
            collected = {}
            with Artifacts(self.context) as artifacts:
                self.assertEqual(_publication_evidence(artifacts, needs, jobs, "1.0.0", collected.__setitem__),
                                 expected_assets)
            self.assertEqual(collected["signed-assets"].data, signed_digests)
            self.assertEqual(collected["signed-assets"].source.attempt, 2)
            self.assertEqual(collected["release-content"].source.attempt, 1)
            self.assertEqual(collected["release-verification"].source.attempt, 3)
            self.assertEqual(collected["release-verification"].data, report)
            self.assertEqual(run.call_count, 5)
            report["checks"][0]["expected_sha256"] = "f" * 64
            collected = {}
            with Artifacts(self.context) as artifacts:
                _publication_evidence(artifacts, needs, jobs, "1.0.0", collected.__setitem__)
            self.assertEqual(collected["release-verification"].issue, "Conflicting Evidence")
            self.assertIsNone(collected["release-verification"].data)
            missing = {"verify-published-release": {"outputs": {**outputs, "artifact-attempt": ""}}}
            collected = {}
            run.reset_mock()
            with Artifacts(self.context) as artifacts:
                _publication_evidence(artifacts, missing, jobs, "1.0.0", collected.__setitem__)
            self.assertEqual(collected["signed-assets"].issue, "Missing Required Field")
            self.assertFalse(any("signed-release-assets-attempt-" in str(call.args[0])
                                 for call in run.call_args_list))
        run.side_effect = download

        macos = platforms[0]
        artifact_name = "checksums-validated-packages-macos-arm64-attempt-1"
        for payload, expected in (
            (manifest({name: "f" * 64 for name in originals[macos]}), "Conflicting Evidence"),
            (manifest(originals[macos]) * 2, "Duplicate Evidence"),
        ):
            with self.subTest(expected=expected), Artifacts(self.context) as artifacts:
                artifacts_by_name[artifact_name] = payload
                self.assertEqual(signed_checksums(artifacts, None, outputs, "1.0.0",
                                                  expected_assets).issue, expected)
        with Artifacts(self.context) as artifacts:
            future_package = {**outputs, "macos-package-attempt": "3"}
            self.assertEqual(signed_checksums(artifacts, None, future_package, "1.0.0",
                                              expected_assets).issue, "Identity Mismatch")

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_publish_report_uses_terminal_key_and_resolved_job_attempt(self, run):
        record = {"commit": self.context.commit, "version": "1.0.0", "tag": "v1.0.0",
                  "run_url": "https://github.com/owner/repo/actions/runs/4", "assets": [], "checks": []}

        def download(command, **kwargs):
            self.assertIn("release-verification-v1.0.0-attempt-2", command)
            (Path(command[-1]) / "release-verification.json").write_text(json.dumps(record), encoding="utf-8")

        run.side_effect = download
        needs = {"verify-published-release": {"outputs": {"verification-artifact-key": "v1.0.0"}}}
        with Artifacts(self.context) as artifacts:
            self.assertEqual(observed_release_verification(artifacts, needs, {"id": 7, "run_attempt": 2}, "1.0.0").data,
                             record)
            signed = Record(data={"SHA256SUMS.txt": "c" * 64})
            self.assertEqual(observed_release_verification(artifacts, needs, {"id": 7, "run_attempt": 2}, "1.0.0",
                                                          signed=signed).issue, "Conflicting Evidence")
            self.assertEqual(observed_release_verification(artifacts, needs, None, "1.0.0").issue,
                             "Unresolved Producer Attempt")
            self.assertEqual(observed_release_verification(artifacts, {}, {"run_attempt": 2}, "1.0.0").issue,
                             "Missing Required Field")
        self.assertEqual(run.call_count, 1)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_release_content_requires_forwarded_attempt(self, run):
        record = {"sha": self.context.commit, "tag": "v1.0.0"}

        def download(command, **kwargs):
            self.assertIn("validated-release-content-attempt-1", command)
            (Path(command[-1]) / "release-content.json").write_text(json.dumps(record), encoding="utf-8")

        run.side_effect = download
        job = {"id": 7, "run_attempt": 3}
        outputs = {"tag": "v1.0.0", "version": "1.0.0"}
        with Artifacts(self.context) as artifacts:
            self.assertEqual(release_content(artifacts, job, outputs).issue, "Unresolved Producer Attempt")
            self.assertEqual(release_content(artifacts, job, {**outputs, "release-content-artifact-attempt": "1"}).data,
                             record)
        self.assertEqual(run.call_count, 1)
