import json
import subprocess
import tempfile
import unittest
import warnings
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from .fixtures import run_env

from workflow_summary.context import read_context, read_terminal_needs
from workflow_summary.models.context import WorkflowKind
from workflow_summary.models.provenance import Availability, DataValue, EvidenceSource
from workflow_summary.sources.artifacts import Artifacts, zip_metadata
from workflow_summary.sources.jobs import collect_jobs, find_step, producer_source
from workflow_summary.sources.publication import release_verification
from workflow_summary.sources.repository import read_commit_text
from workflow_summary.sources.records import Record
from workflow_summary.sources.validation import installed_host, package_metadata, package_phase


class WorkflowSummarySourceTests(unittest.TestCase):
    def setUp(self):
        self.env = run_env()
        self.context = read_context(WorkflowKind.BRANCH, self.env)

    def test_zero_available_and_unknown_value_rejected(self):
        self.assertEqual(DataValue(Availability.AVAILABLE, 0).value, 0)
        with self.assertRaises(ValueError):
            DataValue(Availability.UNAVAILABLE, 0)

    def test_credentials_event_preserves_separate_commits_without_checkout(self):
        with tempfile.TemporaryDirectory() as directory:
            event = Path(directory) / "event.json"
            event.write_text(json.dumps({"pull_request": {"number": 8, "head": {"sha": "b" * 40}}}), encoding="utf-8")
            env = dict(self.env, GITHUB_WORKSPACE=directory, GITHUB_EVENT_PATH=str(event),
                       GITHUB_EVENT_NAME="pull_request_target", WORKFLOW_SHA="c" * 40)
            context = read_context(WorkflowKind.CREDENTIALS, env)
            self.assertEqual((context.pr_number, context.pr_head_sha, context.trusted_sha), (8, "b" * 40, "c" * 40))
            self.assertIsNone(context.pr_base_sha)
            self.assertIsNone(context.repository_root)
            self.assertEqual(read_terminal_needs(context, {"NEEDS_JSON": '{"job":{"result":"success"}}'}), {})
            self.assertEqual(read_context(WorkflowKind.PR, env).repository_root, Path(directory).resolve())

    @patch("workflow_summary.sources.jobs.subprocess.run")
    def test_attempt_fallback_preserves_new_failure_and_reuses_other_producer(self, run):
        failure = {"id": 76, "name": "package", "conclusion": "failure"}
        previous = {"id": 75, "name": "package", "conclusion": "success"}
        rust = {"id": 74, "name": "rust", "conclusion": "success"}
        run.side_effect = [OSError(), OSError(), self.jobs_response([failure]),
                           self.jobs_response([previous, rust])]
        jobs = collect_jobs(self.context)
        self.assertEqual(jobs["package"]["conclusion"], "failure")
        self.assertEqual(producer_source(self.context, jobs["package"]).value.attempt, 2)
        self.assertEqual(producer_source(self.context, jobs["rust"]).value.attempt, 1)

    def jobs_response(self, jobs):
        return subprocess.CompletedProcess([], 0, json.dumps([{"jobs": [
            {"run_id": self.context.run_id, "head_sha": self.context.commit, **job} for job in jobs
        ]}]).encode())

    @patch("workflow_summary.sources.jobs.subprocess.run")
    def test_jobs_retry_matches_actual_ids_across_attempts(self, run):
        rust = {"id": 75, "name": "rust", "conclusion": "success"}
        package = {"id": 76, "name": "package", "steps": [{"name": "Verify", "outcome": "failure"}]}
        run.side_effect = [OSError(), self.jobs_response([rust, package]), self.jobs_response([package]),
                           self.jobs_response([rust])]
        jobs = collect_jobs(self.context)
        self.assertEqual(run.call_count, 4)
        self.assertEqual(producer_source(self.context, jobs["rust"]).value.attempt, 1)
        self.assertEqual(producer_source(self.context, jobs["package"]).value.job_id, 76)
        self.assertEqual(find_step(jobs["package"], "Verify")["outcome"], "failure")

    @patch("workflow_summary.sources.jobs.subprocess.run")
    def test_unread_new_attempt_never_resolves_older_job(self, run):
        run.side_effect = [self.jobs_response([{"id": 75, "name": "rust", "run_attempt": 1}]), OSError(), OSError()]
        jobs = collect_jobs(self.context)
        self.assertEqual(producer_source(self.context, jobs["rust"]).availability, Availability.UNAVAILABLE)
        self.assertEqual(run.call_count, 3)

    @patch("workflow_summary.sources.jobs.subprocess.run")
    def test_total_api_failure_returns_no_jobs_or_raw_error(self, run):
        private = "private-api-fixture"
        run.side_effect = subprocess.CalledProcessError(1, "gh", stderr=private)
        with patch("sys.stderr") as stderr:
            self.assertEqual(collect_jobs(self.context), {})
        self.assertEqual(run.call_count, 4)
        self.assertNotIn(private, str(stderr.mock_calls))
        self.assertTrue(all("/attempts/1/" not in call.args[0][-1] for call in run.call_args_list))

    @patch("workflow_summary.sources.jobs.subprocess.run")
    def test_conflicting_snapshot_job_id_is_not_used_for_evidence(self, run):
        run.side_effect = [self.jobs_response([{"id": 75, "name": "rust"}]),
                           self.jobs_response([{"id": 99, "name": "rust"}])]
        self.assertIsNone(producer_source(self.context, collect_jobs(self.context).get("rust")).value)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_artifact_identity_duplicate_keys_download_and_cleanup(self, run):
        record = {"run_id": "4", "run_attempt": "1", "commit": self.context.commit,
                  "platform": "macos-arm64", "host": "codex", "phase": "downloader-codex",
                  "version": "1.0.0", "tag": "v1.0.0", "sha256": "d" * 64}
        source = EvidenceSource("owner/repo", 4, self.context.commit, 1, 75,
                                "package-validation-macos-arm64-attempt-1", "record.json")
        paths = []

        def download(command, **kwargs):
            directory = Path(command[-1])
            paths.append(directory)
            (directory / "record.json").write_text(json.dumps(record), encoding="utf-8")
            (directory / "duplicate.json").write_text('{"key":1,"key":2}', encoding="utf-8")
            (directory / "invalid.json").write_text("not json", encoding="utf-8")
            for folder in ("first", "second"):
                (directory / folder).mkdir()
                (directory / folder / "repeated.json").write_text("{}", encoding="utf-8")

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            self.assertEqual(artifacts.read(source, fields=record).data, record)
            for field in record:
                with self.subTest(field=field):
                    self.assertEqual(artifacts.read(source, fields={field: "incorrect"}).issue, "Identity Mismatch")
            for filename in ("duplicate.json", "repeated.json"):
                self.assertEqual(artifacts.read(replace(source, filename=filename), fields={}).issue, "Duplicate Evidence")
            self.assertEqual(artifacts.read(replace(source, filename="invalid.json"), fields={}).issue,
                             "Invalid Evidence")
            self.assertEqual(artifacts.read(replace(source, run_id=3), fields=record).issue, "Identity Mismatch")
            self.assertEqual(run.call_count, 1)
        self.assertFalse(paths[0].exists())

    def test_zip_reads_exact_metadata_and_rejects_duplicate_member(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "package.zip"
            with ZipFile(path, "w") as archive:
                archive.writestr("release-info.json", '{"version":"1.0.0"}')
            self.assertEqual(zip_metadata(path, "release-info.json").data, {"version": "1.0.0"})
            self.assertEqual(zip_metadata(path, "missing.json").issue, "Missing Evidence File")
            with warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                with ZipFile(path, "a") as archive:
                    archive.writestr("release-info.json", "{}")
            self.assertEqual(zip_metadata(path, "release-info.json").issue, "Duplicate Evidence")

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_package_phase_does_not_accept_wrong_platform(self, run):
        source = EvidenceSource("owner/repo", 4, self.context.commit, 2, platform="windows-x64-msvc")
        phase = "downloader-codex"

        def download(command, **kwargs):
            record = {"commit": source.commit, "run_id": "4", "run_attempt": "2",
                      "platform": "macos-arm64", "phase": phase, "exit_code": 0}
            (Path(command[-1]) / f"{phase}.json").write_text(json.dumps(record), encoding="utf-8")

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            self.assertEqual(package_phase(artifacts, source, phase).issue, "Identity Mismatch")

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_package_metadata_uses_the_producer_zip_and_checks_host(self, run):
        source = EvidenceSource("owner/repo", 4, self.context.commit, 2, platform="macos-arm64", host="codex")

        def download(command, **kwargs):
            for host in ("codex", "claude"):
                path = Path(command[-1]) / f"agent-work-kit-v1.0.0-{host}-macos-arm64.zip"
                with ZipFile(path, "w") as archive:
                    record = {"commit": source.commit, "host": "codex", "target": "aarch64-apple-darwin",
                              "version": "1.0.0", "tag": "v1.0.0"}
                    archive.writestr("release-info.json", json.dumps(record))

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            self.assertEqual(package_metadata(artifacts, source, "1.0.0").data["host"], "codex")
            self.assertEqual(package_metadata(artifacts, replace(source, host="claude"), "1.0.0").issue,
                             "Identity Mismatch")
        self.assertEqual(run.call_count, 1)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_installed_host_binds_original_rust_attempt_and_hash(self, run):
        rust = EvidenceSource("owner/repo", 4, self.context.commit, 1, platform="macos-arm64")
        package = replace(rust, attempt=2, host="codex")
        hashes = {"work": "a" * 64, "skill": "b" * 64}
        identity = Record(data={"producer_attempt": "1", "sha256": hashes})

        def download(command, **kwargs):
            record = {"commit": package.commit, "run_id": "4", "run_attempt": "2",
                      "platform": package.platform, "host": package.host, "producer_attempt": "1",
                      "binary_sha256": hashes, "version": "1.0.0"}
            (Path(command[-1]) / "codex-macos-arm64.json").write_text(json.dumps(record), encoding="utf-8")

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            self.assertIsNotNone(installed_host(artifacts, package, rust, identity, "1.0.0").data)
            self.assertEqual(installed_host(artifacts, package, replace(rust, run_id=3), identity, "1.0.0").issue,
                             "Identity Mismatch")
            wrong_hashes = Record(data={"producer_attempt": "1", "sha256": {"work": "f" * 64}})
            self.assertEqual(installed_host(artifacts, package, rust, wrong_hashes, "1.0.0").issue,
                             "Identity Mismatch")
        self.assertEqual(run.call_count, 1)

    @patch("workflow_summary.sources.artifacts.subprocess.run")
    def test_publication_report_checks_run_url_and_duplicate_assets(self, run):
        source = EvidenceSource("owner/repo", 4, self.context.commit, 2)
        version = "1.0.0"

        def download(command, **kwargs):
            run_url = "https://github.com/owner/repo/actions/runs/" + ("4" if "v1.0.0" in command[-3] else "3")
            record = {"version": version, "tag": f"v{version}", "commit": source.commit,
                      "run_url": run_url, "assets": [{"name": "a.zip"}] * 2, "checks": []}
            (Path(command[-1]) / "release-verification.json").write_text(json.dumps(record), encoding="utf-8")

        run.side_effect = download
        with Artifacts(self.context) as artifacts:
            self.assertEqual(release_verification(artifacts, source, "v1.0.0", version).issue, "Duplicate Evidence")
            self.assertEqual(release_verification(artifacts, source, source.commit, version).issue, "Identity Mismatch")

    @patch("workflow_summary.sources.repository.subprocess.run")
    def test_repository_source_uses_fixed_commit_and_explicit_root(self, run):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            context = replace(self.context, repository_root=root)
            run.return_value = subprocess.CompletedProcess([], 0, b'{"version":"1.0.0"}')
            self.assertEqual(read_commit_text(context, "metadata/v1.json").data, '{"version":"1.0.0"}')
            self.assertEqual(run.call_args.args[0], ["git", "show", f"{context.commit}:metadata/v1.json"])
            self.assertEqual(run.call_args.kwargs["cwd"], root)
            self.assertEqual(read_commit_text(context, "../release-info.json").issue, "Identity Mismatch")
            self.assertEqual(read_commit_text(replace(context, commit="HEAD"), "release-info.json").issue, "Identity Mismatch")
            self.assertEqual(run.call_count, 1)
