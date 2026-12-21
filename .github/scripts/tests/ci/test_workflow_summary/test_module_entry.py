"""Exercise the production module entry and writer in a subprocess."""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from . import CI_SCRIPTS
from .fixtures import run_env
from workflow_summary.normalization.summary import normalize_summary
from workflow_summary.rendering.document import render_summary
from workflow_summary.context import read_context
from workflow_summary.generate import generate
from workflow_summary.models.context import WorkflowKind
from workflow_summary.sources.records import Record
from workflow_summary.sources import summary as collection


def workflow_env(directory):
    return {
        **os.environ,
        "PATH": "",
        **run_env(run_id=9, GITHUB_REPOSITORY="example/repo"),
        "GITHUB_STEP_SUMMARY": str(directory / "summary.md"),
        "GITHUB_WORKSPACE": str(directory),
        "WORKFLOW_SHA": "b" * 40,
        "CREDENTIALS_RESULT": "failure",
        "NEEDS_JSON": json.dumps({
            "base-validation": {"result": "failure"},
            "candidate-validation": {"result": "failure"},
            "verify-published-release": {"result": "failure"},
        }),
    }


class EntryTests(unittest.TestCase):
    def test_repository_collection_separates_observed_jobs_and_consumed_attempts(self):
        root = CI_SCRIPTS.parents[2]
        context = read_context(WorkflowKind.BRANCH, workflow_env(root))
        label = "base validation / cli validation / validate and build cli (macOS)"
        job = {"id": 12, "name": label, "conclusion": "failure", "run_attempt": 2}
        needs = {"base-validation": {"result": "failure", "outputs": {
            "macos-cli-attempt": "1", "macos-package-attempt": "2",
        }}}

        def committed_text(context, filename, *, baseline=False):
            if filename == "formal-verification/lean-toolchain":
                return Record(data="leanprover/lean4:v4.36.0\r\n")
            if filename.startswith(".github/workflows/"):
                return Record(data=(context.repository_root / filename).read_text(encoding="utf-8"))
            return Record()

        with patch.object(collection, "collect_jobs", return_value={label: job}), \
                patch.object(collection, "read_commit_text", side_effect=committed_text), \
                patch.object(collection, "run_attempt", return_value={}), \
                patch.object(collection.Artifacts, "_read", return_value=Record(issue="Missing Evidence File")) as read:
            (jobs, job_sources, evidence, sources), options = collection.collect_summary(context, needs)
        self.assertEqual(jobs["validate-and-build-cli-macos"], job)
        self.assertEqual(job_sources["validate-and-build-cli-macos"].attempt, 2)
        rust = sources["macos-arm64", "rust-tests"]
        self.assertEqual(rust.attempt, 1)
        self.assertIsNone(rust.job_id)
        self.assertEqual(sources["macos-arm64", "installer-core"].attempt, 2)
        self.assertEqual(evidence, {})
        self.assertTrue(all(call.args[0].platform == "macos-arm64" for call in read.call_args_list))
        self.assertEqual(options["evidence_issues"]["windows-x64-msvc", "rust-tests"], "Unresolved Producer Attempt")
        markdown = render_summary(normalize_summary(
            context, datetime.now(timezone.utc), needs, jobs, job_sources, evidence, sources, **options,
        ))
        self.assertIn("**Pinned Lean version:** v4.36.0", markdown)

    def test_four_module_entrypoints_write_one_document_with_formal_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            env = workflow_env(root)
            writer = Path(env["GITHUB_STEP_SUMMARY"])
            for kind in ("branch", "pr", "publish", "credentials"):
                with self.subTest(kind=kind):
                    writer.write_bytes(b"Existing content\n")
                    result = self.run_module([kind], env)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    markdown = writer.read_text(encoding="utf-8")
                    self.assertTrue(markdown.startswith("Existing content\n"))
                    self.assertEqual(sum(line.startswith("# ") for line in markdown.splitlines()), 1)
                    self.assertIn("Failed", markdown)
                    self.assertIn("Incomplete", markdown)
                    if kind != "credentials":
                        self.assertIn("**Pinned Lean version:** Unavailable", markdown)

    def test_argument_context_and_writer_errors(self):
        with tempfile.TemporaryDirectory() as directory:
            env = workflow_env(Path(directory))
            for args in ([], ["unknown"], ["branch", "--event"], ["credentials", "pr"]):
                with self.subTest(args=args):
                    self.assertEqual(self.run_module(args, env).returncode, 2)
            self.assertEqual(self.run_module(["credentials"], dict(env, GITHUB_SHA="invalid")).returncode, 1)
            invalid = self.run_module(["credentials"], dict(env, GITHUB_STEP_SUMMARY=directory))
            self.assertEqual(invalid.returncode, 1)
            self.assertNotIn(directory, invalid.stderr)
            self.assertFalse(Path(env["GITHUB_STEP_SUMMARY"]).exists())

    def test_credentials_displays_only_formal_outcome_without_repository_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            env = workflow_env(Path(directory))
            writer = Path(env["GITHUB_STEP_SUMMARY"])
            for raw, expected in (("success", "Passed"), ("failure", "Failed"), ("cancelled", "Cancelled")):
                with self.subTest(raw=raw):
                    result = self.run_module(["credentials"], dict(
                        env, CREDENTIALS_RESULT=raw, RELEASE_ADMIN_TOKEN="private-credentials-fixture",
                    ))
                    self.assertEqual(result.returncode, 0, result.stderr)
                    text = writer.read_text(encoding="utf-8")
                    self.assertIn(f"| Release Credentials | {expected} |", text)
                    for excluded in ("private-credentials-fixture", "Base Validation", "Release Publication",
                                     "Test Statistics", "Runner Environment", "Lean Toolchain", "Lean Proofs and Integrity"):
                        self.assertNotIn(excluded, text)
                    writer.unlink()

    def test_interrupted_generation_before_append_preserves_previous_content(self):
        with tempfile.TemporaryDirectory() as directory:
            env = workflow_env(Path(directory))
            writer = Path(env["GITHUB_STEP_SUMMARY"])
            writer.write_bytes(b"Earlier job content\n")
            with patch("workflow_summary.generate.render_summary", side_effect=KeyboardInterrupt):
                with self.assertRaises(KeyboardInterrupt):
                    generate(WorkflowKind.CREDENTIALS, env)
            self.assertEqual(writer.read_bytes(), b"Earlier job content\n")

    def run_module(self, args, env):
        return subprocess.run([sys.executable, "-B", "-m", "workflow_summary", *args],
                              cwd=CI_SCRIPTS, env=env, capture_output=True, text=True, timeout=30)
