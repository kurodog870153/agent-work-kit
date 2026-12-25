"""Check shared CLI validation commands and cross-platform step parity."""

import json
import os
import tempfile
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

import yaml

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / ".github/scripts/ci"))
from cli_validation_steps import TARGETS, build_release_binaries, set_up_toolchain, simulate_host, consume_binaries
from strict_validation_evidence import REQUIRED_EVIDENCE
from host_simulation.simulation import required_scenario_names


class RustValidationTests(unittest.TestCase):
    @patch("cli_validation_steps.run_checked")
    def test_setup_installs_pinned_toolchain_and_components(self, run_checked):
        with patch.dict(os.environ, {"RUSTUP_TOOLCHAIN": "1.90.0-x86_64-pc-windows-msvc"}):
            set_up_toolchain()
        self.assertEqual(
            [call.args for call in run_checked.call_args_list],
            [
                ("rustup", "toolchain", "install", "1.90.0-x86_64-pc-windows-msvc"),
                ("rustup", "component", "add", "clippy", "rustfmt", "--toolchain", "1.90.0-x86_64-pc-windows-msvc"),
            ],
        )

    @patch("cli_validation_steps.run_checked")
    def test_build_and_simulation_deliver_only_the_tested_binaries(self, run_checked):
        build_release_binaries()
        self.assertEqual([call.args for call in run_checked.call_args_list], [
            ("cargo", "build", "--release", "--locked", "-p", "work-cli", "-p", "skill-cli")])
        for platform, suffix in (("darwin", ""), ("win32", ".exe")):
            with self.subTest(platform=platform), tempfile.TemporaryDirectory() as directory:
                previous = Path.cwd()
                try:
                    os.chdir(directory)
                    Path("target/release").mkdir(parents=True)
                    Path(".ci-results").mkdir()
                    for name in ("work", "skill"):
                        Path(f"target/release/{name}{suffix}").write_bytes(name.encode())
                    label = "windows-x64-msvc" if suffix else "macos-arm64"
                    environment = {"checkout_commit": "a" * 40, "platform": label, "target": TARGETS[label],
                                   "rustc": "rustc test", "cargo": "cargo test", "runner_os": platform,
                                   "runner_arch": "test", "runner_image": "test"}
                    Path(".ci-results/environment.json").write_text(json.dumps(environment), encoding="utf-8")
                    simulation = {key: True for key in REQUIRED_EVIDENCE}
                    simulation.update(independent_skills=["work", "tooling"], work_commands=1, skill_commands=1,
                                      on_demand_sources=1, discussion_versions=1,
                                      host_capability_scenarios={name: {"status": "passed", "scripted_turns": ["input"],
                                         "observed_cli": ["work status: exit 0"], "assertions": ["assertion"]}
                                         for name in required_scenario_names("binary")},
                                      host_record_repair={"status": "passed", "observed_cli": ["work record validate: exit 0"], "assertions": ["unchanged"]})
                    def simulate(*command, env):
                        self.assertEqual(command[1:4], ('-B', '-m', 'host_simulation'))
                        self.assertEqual(Path(env['PYTHONPATH']).name, 'release')
                        self.assertIn(f"target/release/work{suffix}", command)
                        self.assertIn(f"target/release/skill{suffix}", command)
                        Path(".ci-results/binary-host-simulation.json").write_text(json.dumps(simulation), encoding="utf-8")
                    run_checked.side_effect = simulate
                    with patch("cli_validation_steps.sys.platform", platform), patch.dict(os.environ, {
                        "GITHUB_SHA": "a" * 40, "GITHUB_RUN_ID": "123", "GITHUB_RUN_ATTEMPT": "1"}):
                        simulate_host()
                    identity = consume_binaries(Path(".ci-binaries"), label, "a" * 40, "123", "1")
                    self.assertEqual(set(Path(".ci-binaries").iterdir()),
                                     {Path(f".ci-binaries/{name}{suffix}") for name in ("work", "skill")} | {Path(".ci-binaries/binary-identity.json")})
                    for field, value in (("attempt", "2"), ("run", "124"), ("commit", "b" * 40)):
                        with self.subTest(field=field), self.assertRaises(ValueError):
                            consume_binaries(Path(".ci-binaries"), label, value if field == "commit" else "a" * 40,
                                             value if field == "run" else "123", value if field == "attempt" else "1")
                    Path(f".ci-binaries/work{suffix}").write_bytes(b"tampered")
                    with self.assertRaises(ValueError):
                        consume_binaries(Path(".ci-binaries"), label, "a" * 40, "123", "1")
                finally:
                    os.chdir(previous)

    def test_platform_jobs_preserve_scope_and_gate_dependencies(self):
        workflow = yaml.safe_load((ROOT / ".github/workflows/cli-validation.yml").read_text(encoding="utf-8"))
        mac = workflow["jobs"]["validate-and-build-cli-macos"]["steps"]
        windows = workflow["jobs"]["validate-and-build-cli-windows"]["steps"]
        required = {"formatting", "clippy", "workspace-tests", "doc-tests", "test-results-report", "release-build", "binary-simulation"}
        for steps in (mac, windows):
            by_role = {step["id"]: step for step in steps if "id" in step}
            self.assertLessEqual(required, set(by_role))
            positions = {step["id"]: index for index, step in enumerate(steps) if "id" in step}
            for phase in ("workspace-tests", "doc-tests"):
                self.assertLess(positions[phase], positions["test-results-report"])
            self.assertLess(positions["test-results-report"], positions["release-build"])
            self.assertLess(positions["release-build"], positions["binary-simulation"])
            commands = "\n".join(step.get("run", "") for step in steps)
            self.assertNotIn("cargo check", commands)
            self.assertNotIn("--no-run", commands)
            self.assertIn("nextest run --workspace --all-targets --all-features --ignore-default-filter", commands)
            self.assertNotIn("unittest discover", commands)
            upload = next(step for step in steps if step.get("with", {}).get("path") == "cli/.ci-binaries/*")
            self.assertGreater(steps.index(upload), positions["binary-simulation"])
            self.assertTrue(upload["with"]["include-hidden-files"])
            self.assertEqual(upload["with"]["if-no-files-found"], "error")
            checkout = next(step for step in steps if step.get("uses", "").startswith("actions/checkout@"))
            self.assertFalse(checkout["with"]["persist-credentials"])
            self.assertIn("--min-doc-tests 1", by_role["test-results-report"]["run"])
            self.assertEqual(by_role["test-results-report"]["if"], "always()")
            upload = next(step for step in steps if step["name"] == "Upload Rust test evidence")
            self.assertEqual(upload["if"], "always()")
            self.assertLess(positions["test-results-report"], steps.index(upload))
        for source in ("actions/checkout@", "taiki-e/install-action@"):
            self.assertEqual(next(step for step in mac if step.get("uses", "").startswith(source)),
                             next(step for step in windows if step.get("uses", "").startswith(source)))


if __name__ == "__main__":
    unittest.main()
