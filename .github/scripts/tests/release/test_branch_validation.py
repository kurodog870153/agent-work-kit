"""Regression checks for manual validation and nested GitHub instructions."""
import json
import hashlib
import importlib.util
import os
import re
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import zipfile

ROOT = Path(__file__).resolve().parents[4]
WORKFLOWS = ROOT / ".github/workflows"
INSTRUCTIONS = ROOT / "ai-maintainer-instructions"
# Honor PATH explicitly; Windows CreateProcess searches System32 before PATH.
BASH = shutil.which("bash") or "bash"


def parse_yaml(text):
    # Use the same Ruby YAML parser as the workflow allowlist when available.
    if shutil.which("ruby"):
        result = subprocess.run(
            ["ruby", "-e", 'require "yaml"; require "json"; puts JSON.generate(YAML.safe_load(STDIN.read, aliases: true))'],
            input=text, text=True, encoding="utf-8", capture_output=True, check=True)
        return json.loads(result.stdout)
    import yaml
    return yaml.safe_load(text)


def workflow(name):
    return parse_yaml((WORKFLOWS / name).read_text(encoding="utf-8"))


def triggers(data):
    # YAML 1.1 loaders may interpret the unquoted "on" key as true.
    return data.get("on", data.get(True, data.get("true")))


class BranchValidationTests(unittest.TestCase):
    def setUp(self):
        self.branch = workflow("branch-validation.yml")
        self.pr = workflow("pr-release-validation.yml")
        self.base = workflow("validation.yml")
        self.candidate = workflow("release-candidate-validation.yml")

    def test_manual_only_and_concurrency(self):
        self.assertEqual("branch validation", self.branch["name"])
        self.assertEqual("branch validation: ${{ github.ref_name }}", self.branch["run-name"])
        self.assertEqual({"workflow_dispatch": None}, triggers(self.branch))
        self.assertEqual({"pull_request": None}, triggers(self.pr))
        self.assertEqual(
            {"group": "branch-validation-${{ github.ref }}", "cancel-in-progress": True},
            self.branch["concurrency"])
        self.assertEqual({"contents": "read", "actions": "read"}, self.branch["permissions"])
        self.assertFalse((WORKFLOWS / "issue-134-branch-validation.yml").exists())
    def test_pr_and_release_concurrency(self):
        credentials = workflow("pr-release-credentials-validation.yml")
        release = workflow("publish-release.yml")
        self.assertEqual(
            {"group": "pr-release-validation-${{ github.event.pull_request.number }}",
             "cancel-in-progress": True}, self.pr["concurrency"])
        self.assertEqual(
            {"group": "pr-release-credentials-validation-${{ github.event.pull_request.number }}",
             "cancel-in-progress": True}, credentials["concurrency"])
        self.assertEqual(
            {"group": "agent-work-kit-release-${{ github.ref }}",
             "cancel-in-progress": False}, release["concurrency"])
        groups = [data["concurrency"]["group"]
                  for data in (self.branch, self.pr, credentials, release)]
        self.assertEqual(4, len(set(groups)))
        self.assertEqual(
            {"pull_request_target": {"types": ["opened", "synchronize", "reopened",
                                               "ready_for_review"]}}, triggers(credentials))
        self.assertEqual({"push": {"branches": ["main"]}}, triggers(release))
        self.assertEqual({}, credentials["permissions"])
    def test_installed_host_artifact_upload_uses_valid_job_status_context(self):
        jobs = workflow("build-and-validate-packages.yml")["jobs"]
        for platform in ("macos", "windows"):
            with self.subTest(platform=platform):
                steps = jobs[f"build-and-verify-{platform}-package"]["steps"]
                uploads = [step for step in steps if step.get("with", {}).get("path")
                           == "dist/installed-host-simulation/*.json"]
                self.assertEqual(len(uploads), 1)
                upload = uploads[0]
                self.assertEqual(upload["if"], "always()")
                self.assertEqual(upload["with"]["if-no-files-found"],
                                 "${{ job.status == 'success' && 'error' || 'warn' }}")
                self.assertFalse(upload.get("continue-on-error", False))
    def test_credentials_summary_trusted_source_and_token_isolation(self):
        data = workflow("pr-release-credentials-validation.yml")
        self.assertEqual({}, data["permissions"])
        job = data["jobs"]["validate-release-credentials"]
        self.assertNotIn("permissions", job)
        check, prepare, setup, render = job["steps"]
        self.assertEqual({"WORKFLOW_SHA": "${{ github.workflow_sha }}"}, prepare["env"])
        self.assertEqual("always()", prepare["if"])
        for step in (setup, render):
            self.assertEqual("always() && steps.summary-source.outcome == 'success'", step["if"])
            self.assertTrue(step["continue-on-error"])
        self.assertIn("secrets.RELEASE_ADMIN_READ_TOKEN", check["env"]["RELEASE_ADMIN_TOKEN"])
        self.assertIn('git remote add origin "https://github.com/$GITHUB_REPOSITORY.git"', prepare["run"])
        self.assertIn('git fetch --quiet --no-tags --depth=1 --filter=blob:none origin "$WORKFLOW_SHA"', prepare["run"])
        self.assertIn('[[ "$head" = "$WORKFLOW_SHA" ]]', prepare["run"])
        self.assertIn('cp -- .python-version "$temp/.python-version"', prepare["run"])
        self.assertEqual(setup["uses"], "actions/setup-python@v7")
        self.assertEqual(setup["with"], {
            "python-version-file": "${{ steps.summary-source.outputs.directory }}/.python-version"
        })
        self.assertEqual(render["env"], {
            "CREDENTIALS_RESULT": "${{ steps.credentials.outcome }}",
            "SUMMARY_DIRECTORY": "${{ steps.summary-source.outputs.directory }}",
            "SUMMARY_PYTHON": "${{ steps.summary-python.outputs.python-path }}",
        })
        self.assertIn('"$SUMMARY_PYTHON" -B -m workflow_summary credentials', render["run"])
        for step in (prepare, render):
            self.assertIn("env -i PATH=/usr/bin:/bin", step["run"])
            self.assertNotIn("pull_request.head", step["run"])
            self.assertNotIn("RELEASE_ADMIN", step["run"])
            self.assertNotIn("uses", step)

    def test_entrypoints_call_exactly_one_shared_validation_layer(self):
        for source, filename in ((self.branch, "validation.yml"), (self.pr, "release-candidate-validation.yml"),
                                 (workflow("publish-release.yml"), "release-candidate-validation.yml")):
            uses = [job["uses"] for job in source["jobs"].values() if "uses" in job]
            self.assertEqual(uses, [f"./.github/workflows/{filename}"])
        self.assertEqual([job["uses"] for job in self.candidate["jobs"].values() if "uses" in job],
                         ["./.github/workflows/validation.yml"])
        for data in (self.base, self.candidate):
            self.assertIn("workflow_call", triggers(data))
            self.assertFalse(any("-m workflow_summary" in step.get("run", "")
                                 for job in data["jobs"].values() for step in job.get("steps", [])))

    def test_base_dependency_chain_and_fail_closed_confirm(self):
        chain = ("preflight", "cli-ci", "package-ci", "strict-validation-evidence", "confirm-base-validation")
        for previous, current in zip(chain, chain[1:]):
            self.assertEqual(self.base["jobs"][current]["needs"], previous)
        for source, final in ((self.base, "confirm-base-validation"), (self.candidate, "confirm-candidate-validation")):
            confirm = source["jobs"][final]
            self.assertEqual(confirm["if"], "always()")
            step = confirm["steps"][0]
            env = {**os.environ, **dict.fromkeys(step["env"], "success")}
            self.assertEqual(subprocess.run([BASH, "-c", step["run"]], env=env, capture_output=True).returncode, 0)
            for key in step["env"]:
                for status in ("failure", "skipped", "cancelled", "timed_out", "", None):
                    with self.subTest(key=key, status=status):
                        failed_env = {**env, key: status}
                        if status is None:
                            failed_env.pop(key)
                        self.assertNotEqual(subprocess.run([BASH, "-c", step["run"]], env=failed_env, capture_output=True).returncode, 0)

    def test_preflight_checks_are_visible_as_workflow_steps(self):
        steps = self.base["jobs"]["preflight"]["steps"]
        self.assertEqual([step["name"] for step in steps], [
            "Check out selected ref",
            "Set up Ruby for workflow YAML checks",
            "Check workflow YAML syntax",
            "Set up validation Python",
            "Record preflight Python runtime",
            "Check approved workflow actions",
            "Set up validation Python dependencies",
            "Test platform-independent scripts",
            "Set up pinned Lean toolchain",
            "Verify Lean proofs and integrity",
        ])
        for step in (steps[2], *steps[4:]):
            self.assertEqual(step["shell"], "bash")
            self.assertNotIn("if", step)
            self.assertNotIn("continue-on-error", step)
        self.assertEqual(steps[3]["uses"], "actions/setup-python@v7")
        self.assertEqual(steps[3]["with"], {"python-version-file": ".python-version"})
        self.assertEqual(steps[4]["id"], "python-runtime")
        self.assertIn("platform.python_version()", steps[4]["run"])
        self.assertEqual(self.base["jobs"]["preflight"]["outputs"]["python-runtime"],
                         "${{ steps.python-runtime.outputs.evidence }}")
        self.assertIn("pip install PyYAML==6.0.3", steps[6]["run"])
        self.assertEqual(steps[7]["run"].splitlines(), [
            f"python3 -B -m unittest discover -s .github/scripts/tests/{suite} -p 'test_*.py'"
            for suite in ("ci", "release", "version-guard")
        ])

    def test_lean_has_one_required_preflight_path(self):
        job = self.base["jobs"]["preflight"]
        self.assertEqual(job["runs-on"], "ubuntu-latest")
        self.assertNotIn("if", job)
        self.assertNotIn("continue-on-error", job)
        self.assertNotIn("ELAN_HOME", job.get("env", {}))
        setup, verify = job["steps"][-2:]
        for step in (setup, verify):
            self.assertEqual(step["env"]["ELAN_HOME"], "${{ runner.temp }}/validation-elan")
            self.assertEqual(step["working-directory"], "formal-verification")
            self.assertNotIn("if", step)
            self.assertNotIn("continue-on-error", step)
            self.assertEqual(subprocess.run([BASH, "-n"], input=step["run"],
                                           text=True, capture_output=True).returncode, 0)
        self.assertIn("/elan/releases/download/v4.5.0/elan-x86_64-unknown-linux-gnu.tar.gz", setup["run"])
        self.assertIn("797beeb1244d07a6887942f85b32b5c03339c5a69adbb24ffa6ca747eb6bd5e4", setup["run"])
        self.assertIn("sha256sum --check", setup["run"])
        self.assertIn('--no-modify-path --default-toolchain none', setup["run"])
        self.assertIn('toolchain install "$(cat lean-toolchain)"', setup["run"])
        self.assertEqual(verify["run"], "python3 -B scripts/ci.py")
        calls = [(path.name, name) for path in WORKFLOWS.glob("*.yml")
                 for name, data in workflow(path.name)["jobs"].items()
                 for step in data.get("steps", [])
                 if "scripts/ci.py" in step.get("run", "")]
        self.assertEqual(calls, [("validation.yml", "preflight")])
        for source, names in (
            (self.base, ("cli-ci", "package-ci", "strict-validation-evidence")),
            (self.candidate, ("base-validation", "validate-candidate")),
            (workflow("publish-release.yml"), ("candidate-validation", "prepare-release-content",
                                              "create-release-tag", "validate-release-publication",
                                              "verify-and-attest-release-assets", "prepare-and-publish-release")),
        ):
            for name in names:
                stage = source["jobs"][name]
                self.assertNotIn("if", stage, name)
                self.assertNotIn("continue-on-error", stage, name)

    def test_lean_ci_command_stops_on_every_required_failure(self):
        # Exercise the real orchestration; external Lake/Git commands are mocked.
        def load(name):
            spec = importlib.util.spec_from_file_location(
                name, ROOT / "formal-verification/scripts" / f"{name}.py")
            module = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(module)
            return module

        checker = load("check")
        with patch.dict("sys.modules", {"check": checker}):
            entry = load("ci")
        # Model a fresh checkout with no generated Lake state.
        checkout = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        formal_root = checkout / "formal-verification"
        shutil.copytree(ROOT / "os-scripts/common/installer", checkout / "os-scripts/common/installer")
        shutil.copytree(checker.ROOT / "AgentWorkKit", formal_root / "AgentWorkKit")
        for name in ("AgentWorkKit.lean", "lakefile.toml"):
            shutil.copyfile(checker.ROOT / name, formal_root / name)
        self.enterContext(patch.object(checker, "ROOT", formal_root))
        calls = []
        with (formal_root / "lakefile.toml").open("rb") as stream:
            config = tomllib.load(stream)
        versions = {package["name"]: package["rev"] for package in config["require"]}
        tag_commits = {"mathlib": "a" * 40, "cslib": "b" * 40}
        head_commits = tag_commits.copy()

        def execute(args, **kwargs):
            self.assertEqual(kwargs["cwd"], formal_root)
            self.assertTrue(kwargs["check"])
            calls.append(tuple(args))
            if args == ["lake", "update"]:
                self.assertEqual(kwargs["env"]["MATHLIB_NO_CACHE_ON_UPDATE"], "1")
            if args[0] == "git":
                package = Path(args[2]).name
                self.assertEqual(args[3:], ["rev-parse", "HEAD", f"refs/tags/{versions[package]}^0"])
                return subprocess.CompletedProcess(
                    args, 0, stdout=f"{head_commits[package]}\n{tag_commits[package]}\n")

        with patch.object(checker.subprocess, "run", side_effect=execute):
            entry.main()
        expected = list(calls)
        calls.clear()
        with patch.dict(head_commits, {"cslib": "0" * 40}):
            with patch.object(checker.subprocess, "run", side_effect=execute):
                with self.assertRaisesRegex(SystemExit, "cslib: expected"):
                    entry.main()
        self.assertEqual(calls[-1][3:], ("rev-parse", "HEAD", f"refs/tags/{versions['cslib']}^0"))
        self.assertEqual(expected[0], ("lake", "update"))
        cache = next(command for command in expected if command[:3] == ("lake", "exe", "cache"))
        self.assertEqual(cache[3:6], ("get", "--repo=leanprover-community/mathlib4", "--cache-from=master"))
        self.assertTrue(all(name.startswith("Mathlib.") for name in cache[6:]))
        self.assertGreater(len(cache[6:]), 0)
        self.assertEqual(expected[-3:-1], [("lake", "clean", "agent-work-kit"), ("lake", "build")])
        self.assertEqual(expected[-1][:5], ("lake", "env", "lean", "--run", "scripts/audit.lean"))
        self.assertIn("AgentWorkKit", expected[-1][5:])
        for index, command in enumerate(expected):
            with self.subTest(command=command):
                calls.clear()

                def fail(args, **kwargs):
                    result = execute(args, **kwargs)
                    if len(calls) == index + 1:
                        raise subprocess.CalledProcessError(17, args)
                    return result

                with patch.object(checker.subprocess, "run", side_effect=fail):
                    with self.assertRaises(subprocess.CalledProcessError) as caught:
                        entry.main()
                self.assertEqual(caught.exception.returncode, 17)
                self.assertEqual(calls, expected[:index + 1])

    def test_adjacent_outputs_never_read_transitive_needs(self):
        for path in WORKFLOWS.glob("*.yml"):
            jobs = workflow(path.name).get("jobs", {})
            for name, job in jobs.items():
                needs = job.get("needs", [])
                needs = [needs] if isinstance(needs, str) else needs
                references = set(re.findall(r"needs\.([a-z0-9-]+)\.", json.dumps(job)))
                self.assertLessEqual(references, set(needs), (path.name, name))
        for source, terminal in ((self.base, "confirm-base-validation"), (self.candidate, "confirm-candidate-validation")):
            output = triggers(source)["workflow_call"]["outputs"]
            for platform in ("macos", "windows"):
                for suffix in ("cli-attempt", "package-attempt"):
                    key = f"{platform}-{suffix}"
                    self.assertEqual(output[key]["value"], f"${{{{ jobs.{terminal}.outputs.{key} }}}}")

        publish = workflow("publish-release.yml")["jobs"]
        forwarded = ("macos-cli-attempt", "windows-cli-attempt",
                     "macos-package-attempt", "windows-package-attempt")
        for current, previous in (
            ("verify-and-attest-release-assets", "validate-release-publication"),
            ("prepare-and-publish-release", "verify-and-attest-release-assets"),
            ("verify-published-release", "prepare-and-publish-release"),
        ):
            for key in forwarded:
                self.assertEqual(publish[current]["outputs"][key],
                                 f"${{{{ needs.{previous}.outputs.{key} }}}}")
        for current, previous in (
            ("prepare-and-publish-release", "verify-and-attest-release-assets"),
            ("verify-published-release", "prepare-and-publish-release"),
        ):
            for key in ("artifact-attempt", "manifest_sha256", "release-content-artifact-attempt", "tag", "version"):
                self.assertEqual(publish[current]["outputs"][key],
                                 f"${{{{ needs.{previous}.outputs.{key} }}}}")
        self.assertEqual(publish["generate-workflow-summary"]["needs"], "verify-published-release")

    def test_common_validation_is_read_only_and_packages_do_not_rebuild(self):
        for filename in ("validation.yml", "release-candidate-validation.yml", "cli-validation.yml", "build-and-validate-packages.yml"):
            data = workflow(filename)
            self.assertNotIn("write", data.get("permissions", {}).values())
            for job in data["jobs"].values():
                self.assertNotIn("write", job.get("permissions", {}).values())
            text = (WORKFLOWS / filename).read_text(encoding="utf-8")
            self.assertNotIn("secrets.", text)
        package = (WORKFLOWS / "build-and-validate-packages.yml").read_text(encoding="utf-8")
        data = workflow("build-and-validate-packages.yml")
        self.assertEqual({"macos-cli-attempt", "windows-cli-attempt"}, set(triggers(data)["workflow_call"]["inputs"]))
        jobs = data["jobs"]
        self.assertEqual({job for platform in ("macos", "windows")
                          for job in (f"build-and-verify-{platform}-package",
                                      f"verify-{platform}-release-package-checksums")}, set(jobs))
        self.assertNotIn("cargo build", package)
        self.assertIn("validated-binaries-", package)
        self.assertIn("cli_validation_steps.py consume", package)
        self.assertIn("release/native", package)
        # Fresh Package runners consume binaries, not the Rust Producer's Cargo cache.
        # Fetch locked dependencies before the independent offline Source Installer build.
        for platform in ("macos", "windows"):
            with self.subTest(platform=platform):
                steps = jobs[f"build-and-verify-{platform}-package"]["steps"]
                fetch = [(index, step) for index, step in enumerate(steps)
                         if "cargo fetch" in step.get("run", "")]
                self.assertEqual(len(fetch), 1)
                index, step = fetch[0]
                self.assertEqual(step["working-directory"], "cli")
                self.assertEqual(step["run"].strip(), "cargo fetch --locked")
                self.assertNotIn("continue-on-error", step)
                self.assertNotIn("if", step)
                install_toolchain = next(i for i, item in enumerate(steps)
                                         if "rustup toolchain install" in item.get("run", ""))
                offline_e2e = next(i for i, item in enumerate(steps) if item.get("id") == "installed-e2e")
                self.assertLess(install_toolchain, index)
                self.assertLess(index, offline_e2e)

    def test_publication_waits_for_candidate_and_reuses_verified_packages(self):
        jobs = workflow("publish-release.yml")["jobs"]
        chain = ("candidate-validation", "prepare-release-content", "create-release-tag", "validate-release-publication",
                 "verify-and-attest-release-assets", "prepare-and-publish-release", "verify-published-release")
        for previous, current in zip(chain, chain[1:]):
            self.assertEqual(jobs[current]["needs"], previous)
        self.assertNotIn("package-ci", jobs)
        self.assertNotIn("cli-ci", jobs)
        tag = jobs["create-release-tag"]
        self.assertEqual(tag["permissions"], {"contents": "write"})
        runs = "\n".join(step.get("run", "") for step in tag["steps"])
        self.assertLess(runs.index("verify-content"), runs.index("release_tag_creation.py"))
        verify = jobs["verify-and-attest-release-assets"]
        verifiers = [(index, step) for index, step in enumerate(verify["steps"])
                     if step.get("uses") == "./.github/actions/verify-release-package-checksums"]
        self.assertEqual(len(verifiers), 2)
        manifest_index = next(index for index, step in enumerate(verify["steps"])
                              if "release_package.py checksums" in step.get("run", ""))
        attest_index = next(index for index, step in enumerate(verify["steps"])
                            if step.get("uses", "").startswith("actions/attest@"))
        for (index, step), platform, key in zip(verifiers, ("macos-arm64", "windows-x64-msvc"), ("macos", "windows")):
            attempt = "${{ needs.validate-release-publication.outputs." + key + "-package-attempt }}"
            self.assertEqual(step["with"], {"platform": platform,
                             "package-artifact": f"validated-packages-{platform}-attempt-{attempt}",
                             "checksum-artifact": f"checksums-validated-packages-{platform}-attempt-{attempt}"})
            self.assertNotIn("continue-on-error", step)
            self.assertNotIn("if", step)
            self.assertLess(index, manifest_index)
        self.assertLess(manifest_index, attest_index)
        self.assertFalse(any(" package --" in step.get("run", "") for step in verify["steps"]))

    def test_summary_has_one_writer_and_only_terminal_dependency(self):
        for filename, terminal, kind in (
            ("branch-validation.yml", "base-validation", "branch"),
            ("pr-release-validation.yml", "candidate-validation", "pr"),
            ("publish-release.yml", "verify-published-release", "publish"),
        ):
            jobs = workflow(filename)["jobs"]
            summary = jobs["generate-workflow-summary"]
            self.assertEqual(summary["needs"], terminal)
            self.assertEqual(summary["if"], "always()")
            self.assertTrue(summary["continue-on-error"])
            self.assertEqual(summary["permissions"], {"contents": "read", "actions": "read"})
            writers = [step for job in jobs.values() for step in job.get("steps", [])
                       if "-m workflow_summary" in step.get("run", "")]
            self.assertEqual(writers, [summary["steps"][-1]])
            self.assertEqual(writers[0]["run"], f"python3 -B -m workflow_summary {kind}")
            self.assertEqual(writers[0]["working-directory"], ".github/scripts/ci")

    def test_original_package_checksums_reject_changed_zip_and_incomplete_manifest(self):
        action = parse_yaml((ROOT / ".github/actions/verify-release-package-checksums/action.yml").read_text(encoding="utf-8"))
        command = action["runs"]["steps"][-1]["run"]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script_dir = root / ".github/scripts/release"
            script_dir.mkdir(parents=True)
            shutil.copyfile(ROOT / ".github/scripts/release/release_package_integrity.py", script_dir / "release_package_integrity.py")
            (root / "VERSION").write_bytes(b"1.2.3\n")
            dist = root / "dist"
            dist.mkdir()
            for platform in ("macos-arm64", "windows-x64-msvc"):
                archives = []
                for host in ("codex", "claude"):
                    archive = dist / f"agent-work-kit-v1.2.3-{host}-{platform}.zip"
                    with zipfile.ZipFile(archive, "w") as stream:
                        for name, data in (("data", "original"),
                                           ("SHA256SUMS", f"{hashlib.sha256(b'original').hexdigest()}  data\n")):
                            member = zipfile.ZipInfo(name)
                            member.external_attr = (stat.S_IFREG | 0o644) << 16
                            stream.writestr(member, data)
                    archives.append(archive)
                lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in archives]
                manifest = dist / "SHA256SUMS.txt"
                original_zip = archives[0].read_bytes()
                for change in ("valid", "missing_manifest", "missing_host", "duplicate", "wrong_digest", "changed_zip"):
                    with self.subTest(platform=platform, change=change):
                        manifest.write_bytes("".join(lines).encode("ascii"))
                        if change == "missing_manifest": manifest.unlink()
                        elif change == "missing_host": manifest.write_bytes(lines[0].encode("ascii"))
                        elif change == "duplicate": manifest.write_bytes("".join(lines + lines[:1]).encode("ascii"))
                        elif change == "wrong_digest": manifest.write_bytes(("0" * 64 + "".join(lines)[64:]).encode("ascii"))
                        elif change == "changed_zip":
                            # Appending ZIP metadata preserves internal integrity but changes its original SHA256.
                            with zipfile.ZipFile(archives[0], "a") as stream:
                                stream.comment = b"changed after validation"
                        completed = subprocess.run([BASH, "-e", "-c", command], cwd=root,
                                                   env={**os.environ, "PLATFORM": platform}, capture_output=True, text=True)
                        if change == "valid":
                            self.assertEqual(completed.returncode, 0, completed.stdout + completed.stderr)
                        else:
                            self.assertNotEqual(completed.returncode, 0, completed.stdout + completed.stderr)
                        archives[0].write_bytes(original_zip)


class GitHubInstructionsTests(unittest.TestCase):
    def test_nested_discovery_and_frontmatter(self):
        self.assertFalse((INSTRUCTIONS / "issues").exists())
        github = INSTRUCTIONS / "github"
        self.assertEqual({"actions", "issues"}, {path.name for path in github.iterdir() if path.is_dir()})
        readme = (INSTRUCTIONS / "README.md").read_text(encoding="utf-8")
        self.assertIn("[github/](github/)", readme)
        self.assertNotIn("[issues/](issues/)", readme)
        candidates = {}
        # Test the documented recursive discovery; do not add a runtime loader.
        for path in github.rglob("*.md"):
            source = path.read_text(encoding="utf-8")
            self.assertTrue(source.startswith("---\n"), path)
            _, frontmatter, body = source.split("---", 2)
            metadata = parse_yaml(frontmatter)
            self.assertEqual({"name", "description", "metadata"}, set(metadata))
            self.assertTrue(metadata["name"].strip())
            self.assertTrue(metadata["description"].strip())
            self.assertEqual({"tags"}, set(metadata["metadata"]))
            tags = metadata["metadata"]["tags"]
            self.assertTrue(tags)
            self.assertEqual(len(tags), len(set(tags)))
            for tag in tags:
                self.assertRegex(tag, r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
            self.assertEqual(1, len(re.findall(r"^# .+$", body, re.MULTILINE)))
            candidates[path.relative_to(github).as_posix()] = metadata
        self.assertEqual({"actions/validation.md", "actions/summary.md", "actions/testing-architecture.md",
                          "issues/github-issue-planning.md"},
                         set(candidates))
        self.assertIn("Workflow", candidates["actions/validation.md"]["description"])
        self.assertIn("GitHub Issue", candidates["issues/github-issue-planning.md"]["description"])
        self.assertIn("branch-validation", candidates["actions/validation.md"]["metadata"]["tags"])
        self.assertIn("GitHub Step Summary", candidates["actions/summary.md"]["description"])
        self.assertIn("workflow-summary", candidates["actions/summary.md"]["metadata"]["tags"])
        self.assertIn("task-planning", candidates["issues/github-issue-planning.md"]["metadata"]["tags"])


if __name__ == "__main__":
    unittest.main()
