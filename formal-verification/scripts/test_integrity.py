"""Deliberate failures in disposable copies; never edit the working library.

Requires the normal Lake dependencies to be available. The upstream package
cache is shared, while every project's sources and build outputs are isolated.
"""

from contextlib import contextmanager
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import check


@contextmanager
def isolated(*, dependencies=True):
    with tempfile.TemporaryDirectory(prefix="proof-integrity-") as directory:
        root = Path(directory) / "formal-verification"
        root.mkdir()
        for relative in ("os-scripts/common/installer", ".github/scripts/release/installer_contract.py"):
            source = check.ROOT.parent / relative
            target = root.parent / relative
            if source.is_dir():
                shutil.copytree(source, target)
            else:
                target.parent.mkdir(parents=True)
                shutil.copy2(source, target)
        for name in ("AgentWorkKit", "scripts"):
            shutil.copytree(check.ROOT / name, root / name, ignore=shutil.ignore_patterns("__pycache__"))
        for name in ("AgentWorkKit.lean", "lakefile.toml", "lean-toolchain", "lake-manifest.json"):
            shutil.copy2(check.ROOT / name, root / name)
        if dependencies:
            (root / ".lake").mkdir()
            (root / ".lake/packages").symlink_to(check.ROOT / ".lake/packages", target_is_directory=True)
        yield root


def command(root, *args):
    return subprocess.run(args, cwd=root, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


class IntegrityTests(unittest.TestCase):
    def rejected(self, mutation, reason):
        with isolated() as root:
            mutation(root)
            result = command(root, sys.executable, "-B", "scripts/check.py")
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn(reason, result.stdout)

    def append(self, text):
        def mutate(root):
            path = root / "AgentWorkKit/Work/Records.lean"
            path.write_text(path.read_text(encoding="utf-8") + "\n" + text + "\n")
        return mutate

    def test_installer_projection_rejects_changed_inputs_and_output(self):
        with isolated(dependencies=False) as root:
            source = root.parent / "os-scripts/common/installer"
            projection = root / "AgentWorkKit/Installer/Contract.lean"
            for path, before, after in (
                    (source / "options.tsv", "-h\t--help", "-h\t--host"),
                    (source / "state.tsv", "256", "257"),
                    (source / "transaction.tsv", "phase\tcommit\t-\t4\n", ""),
                    (projection, '"--help"', '"--other"')):
                with self.subTest(path=path):
                    data = path.read_bytes()
                    changed = data.replace(before.encode(), after.encode(), 1)
                    self.assertNotEqual(changed, data)
                    path.write_bytes(changed)
                    result = command(root, sys.executable, "-B", "scripts/check.py")
                    self.assertNotEqual(result.returncode, 0, result.stdout)
                    self.assertIn("installer contract", result.stdout.lower())
                    path.write_bytes(data)
            (source / "identity.tsv").unlink()
            result = command(root, sys.executable, "-B", "scripts/check.py")
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn("Missing or unsafe installer contract", result.stdout)

    def test_wrong_proof(self):
        self.rejected(self.append("theorem broken : False := by exact True.intro"), "Type mismatch")

    def test_sorry(self):
        self.rejected(self.append("theorem broken : False := by sorry"), "forbidden proof/source mechanism")

    def test_unapproved_axiom(self):
        self.rejected(self.append("axiom broken : False"), "forbidden proof/source mechanism")

    def test_unsafe_native_and_skip_kernel(self):
        for text in ("unsafe def broken : Nat := 0", "theorem broken : True := by native_decide",
                     "set_option debug.skipKernelTC true"):
            with self.subTest(text=text):
                self.rejected(self.append(text), "forbidden proof/source mechanism")

    def test_unimported_module(self):
        def mutate(root):
            (root / "AgentWorkKit/Unimported.lean").write_text(
                "module\npublic import Init\npublic theorem unreachable : True := True.intro\n")
        self.rejected(mutate, "module not imported: AgentWorkKit.Unimported")

    def test_deleted_import(self):
        def mutate(root):
            path = root / "AgentWorkKit.lean"
            path.write_text(path.read_text(encoding="utf-8").replace("public import AgentWorkKit.Release.Witnesses\n", ""))
        self.rejected(mutate, "module not imported: AgentWorkKit.Release.Witnesses")

    def test_deleted_referenced_property(self):
        def mutate(root):
            path = root / "AgentWorkKit/Work/Records.lean"
            path.write_text(path.read_text(encoding="utf-8").replace("theorem append_preserves_read", "theorem renamed_property", 1))
        self.rejected(mutate, "Unknown identifier")

    def test_empty_property_module(self):
        def mutate(root):
            path = root / "AgentWorkKit/Release/Witnesses.lean"
            path.write_text("module\npublic import AgentWorkKit.Release.Candidate\npublic def value : Nat := 1\n")
        self.rejected(mutate, "business module has no stated property: AgentWorkKit/Release/Witnesses.lean")

    def test_kernel_option_configuration(self):
        def mutate(root):
            path = root / "lakefile.toml"
            path.write_text(path.read_text(encoding="utf-8").replace("autoImplicit = false", 'autoImplicit = false\n"debug.skipKernelTC" = true'))
        self.rejected(mutate, "unreviewed Lean options")

    def test_compiled_axiom_layer(self):
        # Bypass the lexical check deliberately to exercise the independent
        # environment audit, rather than claiming a regex proves axiom closure.
        with isolated() as root:
            self.append("axiom illicit : False\ntheorem illicit_use : False := illicit")(root)
            build = command(root, "lake", "build")
            self.assertEqual(build.returncode, 0, build.stdout)
            result = command(root, "lake", "env", "lean", "--run", "scripts/audit.lean", *check.discover())
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertRegex(result.stdout, "project axiom: illicit|unapproved transitive axiom: .*illicit")

    def test_compiled_sorry_layer(self):
        # Only this disposable fixture permits the warning so a compiled sorry
        # reaches the axiom-closure layer. Normal check.py rejects both edits.
        with isolated() as root:
            self.append("theorem illicit_sorry : False := by sorry")(root)
            config = root / "lakefile.toml"
            config.write_text(config.read_text().replace("warningAsError = true", "warningAsError = false"))
            build = command(root, "lake", "build")
            self.assertEqual(build.returncode, 0, build.stdout)
            result = command(root, "lake", "env", "lean", "--run", "scripts/audit.lean", *check.discover())
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertRegex(result.stdout, "unapproved transitive axiom: .*sorryAx")

    def replace_source(self, relative, before, after):
        def mutate(root):
            path = root / relative
            source = path.read_text(encoding="utf-8")
            self.assertEqual(source.count(before), 1, "mutation must reach its intended rule")
            path.write_text(source.replace(before, after, 1), encoding="utf-8")
        return mutate

    def test_required_instruction_cannot_be_weakened(self):
        self.rejected(self.replace_source(
            "AgentWorkKit/Skill/Obligations.lean",
            "| .required => true", "| .required => false"), "unsolved goals")

    def test_publication_cannot_skip_instruction_approval_order(self):
        self.rejected(self.replace_source(
            "AgentWorkKit/Work/Protocol.lean",
            "| .published => [.approved]", "| .published => []"), "unsolved goals")

    def test_unknown_effect_cannot_be_made_retryable(self):
        self.rejected(self.replace_source(
            "AgentWorkKit/Work/Protocol.lean",
            "decide (knowledge = .observedCompatible)",
            "decide (knowledge ≠ .observedConflict)"), "Type mismatch")


if __name__ == "__main__":
    unittest.main(verbosity=2)
