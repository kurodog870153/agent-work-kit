import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest

from . import CI_SCRIPTS
from .test_module_entry import workflow_env

WORKFLOW = CI_SCRIPTS.parent.parent / "workflows/pr-release-credentials-validation.yml"


def bash_path(path):
    path = path.resolve()
    if os.name == "nt":
        return f"/{path.drive[0].lower()}/{path.as_posix()[3:]}"
    return str(path)


def executable(path, body):
    path.write_text("#!/usr/bin/env bash\nset -eu\n" + body, encoding="utf-8", newline="\n")
    path.chmod(0o755)


class CredentialsBootstrapTests(unittest.TestCase):
    def test_bootstrap_executes_only_a_verified_package_and_cleans_up(self):
        if os.name == "nt":
            bash = Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Git/bin/bash.exe"
            if not bash.is_file():
                self.skipTest("Git Bash is unavailable")
        else:
            bash = shutil.which("bash")
            if not bash:
                self.skipTest("Bash is unavailable")
        workflow = WORKFLOW.read_text(encoding="utf-8")
        step = workflow.split("      - name: Generate workflow summary\n", 1)[1]
        bootstrap = textwrap.dedent(step.split("        run: |\n", 1)[1])
        self.assertIn("permissions: {}", workflow)
        self.assertIn("WORKFLOW_SHA: ${{ github.workflow_sha }}", step)
        for denied in ("pull_request.head", "GH_TOKEN", "RELEASE_ADMIN_TOKEN", "Authorization", "curl"):
            self.assertNotIn(denied, bootstrap)

        for mode, calls, status in (
            ("passed", True, "Passed"), ("failed", True, "Failed"), ("invalid-sha", False, None),
            ("fetch-error", True, None), ("checkout-error", True, None), ("head-error", True, None),
            ("wrong-head", True, None), ("missing-package", True, None),
        ):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                runner = root / "runner"
                runner.mkdir()
                tools = root / "bin"
                tools.mkdir()
                trace = root / "trace"
                mode_arg = shlex.quote(mode)
                executable(tools / "git", f"""
[[ -z "${{GH_TOKEN+x}}${{GIT_CONFIG_COUNT+x}}${{GIT_DIR+x}}${{PYTHONPATH+x}}${{RELEASE_ADMIN_TOKEN+x}}" ]]
[[ "$GIT_ALLOW_PROTOCOL" == https && "$GIT_TERMINAL_PROMPT" == 0 ]]
[[ "$GIT_CONFIG_NOSYSTEM" == 1 && "$GIT_CONFIG_GLOBAL" == /dev/null ]]
printf '%s\\n' "$*" >> {shlex.quote(bash_path(trace))}
case "$1" in
  init) mkdir -p -- "${{@: -1}}" ;;
  fetch) [[ {mode_arg} != fetch-error ]] ;;
  checkout)
    [[ {mode_arg} != checkout-error ]]
    if [[ {mode_arg} != missing-package ]]; then
      mkdir -p .github/scripts/ci
      cp -R -- {shlex.quote(bash_path(CI_SCRIPTS / "workflow_summary"))} .github/scripts/ci/
      echo 'raise AssertionError("Repository sources loaded by Credentials")' > .github/scripts/ci/workflow_summary/sources/__init__.py
      touch .github/scripts/ci/untrusted_sibling.py
    fi ;;
  rev-parse)
    [[ {mode_arg} != head-error ]]
    if [[ {mode_arg} == wrong-head ]]; then echo {'a' * 40}; else echo "$WORKFLOW_SHA"; fi ;;
esac
""")
                executable(tools / "gh", "exit 93\n")
                executable(tools / "python3", f"""
[[ "$PWD" == */python && -d workflow_summary && ! -f untrusted_sibling.py ]]
[[ "$PYTHONNOUSERSITE" == 1 && -z "${{PYTHONHOME+x}}${{PYTHONPATH+x}}${{GH_TOKEN+x}}" ]]
[[ "$*" == '-B -m workflow_summary credentials' ]]
printf 'python\\n' >> {shlex.quote(bash_path(trace))}
exec {shlex.quote(bash_path(Path(sys.executable)))} "$@"
""")
                env = dict(workflow_env(root), RUNNER_TEMP=bash_path(runner), GH_TOKEN="injected",
                           PATH=os.environ.get("PATH", ""),
                           RELEASE_ADMIN_TOKEN="injected", GIT_CONFIG_COUNT="1", GIT_DIR="injected",
                           PYTHONPATH="injected", PYTHONHOME="injected", CREDENTIALS_STARTED="1",
                           CREDENTIALS_RESULT="success" if mode == "passed" else "failure")
                if mode == "invalid-sha":
                    env["WORKFLOW_SHA"] = "main"
                # Keep the selected Bash for the Bootstrap and mock executables.
                # The checked-in Bootstrap body and real Python invocation stay intact.
                tool_path = f"{bash_path(tools)}:{bash_path(Path(bash).parent)}:/usr/bin:/bin"
                program = bootstrap.replace("PATH=/usr/bin:/bin",
                                            f"PATH={shlex.quote(tool_path)}", 1)
                result = subprocess.run([str(bash), "--noprofile", "--norc", "-s"], input=program,
                                        cwd=root, env=env, text=True, encoding="utf-8", capture_output=True, timeout=30)
                self.assertEqual(list(runner.iterdir()), [])
                self.assertEqual(trace.exists(), calls)
                summary = Path(env["GITHUB_STEP_SUMMARY"])
                self.assertEqual(summary.exists(), status is not None, result.stdout + result.stderr)
                if calls:
                    log = trace.read_text(encoding="utf-8")
                    self.assertIn("remote add origin https://github.com/example/repo.git\n", log)
                    self.assertIn("sparse-checkout set --no-cone /.github/scripts/ci/workflow_summary/\n", log)
                    self.assertIn(f"fetch --quiet --no-tags --depth=1 --filter=blob:none origin {'b' * 40}\n", log)
                    self.assertEqual("python\n" in log, status is not None)
                if status:
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    self.assertIn(status, summary.read_text(encoding="utf-8"))
                else:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("Trusted workflow summary failed.", result.stdout)
