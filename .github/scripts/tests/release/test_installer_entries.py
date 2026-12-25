"""Check public installer entries at the release boundary."""

import csv
import sys
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / ".github/scripts/release"))
from release_package import PLATFORMS
from installer_contract import load_contract, SOURCE, HEADERS
import tempfile
import shutil


class InstallerEntryTests(unittest.TestCase):
    def test_both_parsers_use_one_option_catalog(self):
        catalog = ROOT / "os-scripts/common/installer/options.tsv"
        with catalog.open(encoding="utf-8", newline="") as stream:
            rows = list(csv.DictReader(stream, delimiter="\t"))
        self.assertEqual({"kind", "name", "canonical", "arity", "value_kind"}, set(rows[0]))
        names = [row["name"] for row in rows]
        self.assertTrue(names)
        self.assertEqual(len(names), len(set(names)))
        self.assertTrue(all(row["kind"] == "option" for row in rows))
        for platform, suffix in (("mac", "sh"), ("windows", "ps1")):
            parser = ROOT / "os-scripts" / platform / "installer/cli" / f"parse-options.{suffix}"
            loader = parser.parents[1] / f"contract.{suffix}"
            self.assertIn("options.tsv", loader.read_text(encoding="utf-8"))
            self.assertIn("installer_cli_option" if platform == "mac" else "canonical", parser.read_text(encoding="utf-8"))

    def test_contract_rejects_invalid_tables(self):
        with tempfile.TemporaryDirectory() as directory:
            repository = Path(directory)
            shutil.copytree(ROOT / SOURCE, repository / SOURCE)
            self.assertEqual(set(load_contract(repository)), set(HEADERS))
            for table in HEADERS:
                path = repository / SOURCE / (table + ".tsv")
                original = path.read_bytes()
                lines = original.splitlines(keepends=True)
                for invalid in (b"\xef\xbb\xbf" + original, original.replace(b"\n", b"\r\n"),
                                original[:-1], original + lines[-1], b"".join(lines[:-1]),
                                original.replace(b"\t", b"\t\t", 1), original.replace(b"\n", b"\x00\n", 1),
                                b"".join([lines[0], lines[2], lines[1], *lines[3:]])):
                    with self.subTest(table=table, invalid=invalid[:32]):
                        path.write_bytes(invalid)
                        with self.assertRaises(ValueError):
                            load_contract(repository)
                path.unlink()
                with self.assertRaises(ValueError):
                    load_contract(repository)
                path.write_bytes(original)
            for table, before, after in (
                    ("options", b"-h\t--help", b"-h\t--host"), ("options", b"1\thost", b"0\thost"),
                    ("identity", b".agents", b".claude"), ("resources", b"skills/work", b"../work"),
                    ("state", b"256", b"257"), ("transaction", b"directory\t1", b"directory\t2"),
                    ("global-policy", b"unknown-different\tskip", b"unknown-different\treplace")):
                path = repository / SOURCE / (table + ".tsv")
                original = path.read_bytes()
                path.write_bytes(original.replace(before, after))
                with self.subTest(table=table), self.assertRaises(ValueError):
                    load_contract(repository)
                path.write_bytes(original)

    def test_only_formal_entries_are_exposed(self):
        for platform, suffix in (("mac", "command"), ("windows", "bat")):
            directory = ROOT / "os-scripts" / platform
            expected = {f"install-agent-work-kit-from-{source}.{suffix}"
                        for source in ("source", "package", "github-release")}
            entries = list(directory.glob(f"install-*.{suffix}"))
            self.assertEqual(expected, {path.name for path in entries})
            self.assertTrue(all(path.is_file() and not path.is_symlink() for path in entries))

    def test_source_and_package_entries_use_shared_core(self):
        mac = ROOT / "os-scripts" / "mac"
        source = (mac / "install-agent-work-kit-from-source.command").read_text(encoding="utf-8")
        package = (mac / "install-agent-work-kit-from-package.command").read_text(encoding="utf-8")
        core = (mac / "installer" / "install" / "install-core.sh").read_text(encoding="utf-8")
        transaction = (mac / "installer" / "transaction" / "transaction.sh").read_text(encoding="utf-8")
        self.assertIn("installer_run source", source)
        self.assertIn("verify_release_package", package)
        self.assertIn("installer_run package", package)
        self.assertIn("work-install-lock", core)
        self.assertIn("installer_run()", core)
        self.assertIn("staged", transaction)
        self.assertIn("backup", transaction)

        windows = ROOT / "os-scripts" / "windows"
        source = (windows / "install-agent-work-kit-from-source.bat").read_text(encoding="utf-8")
        package = (windows / "install-agent-work-kit-from-package.bat").read_text(encoding="utf-8")
        core = (windows / "installer" / "install" / "install-core.ps1").read_text(encoding="utf-8")
        transaction = (windows / "installer" / "transaction" / "transaction.ps1").read_text(encoding="utf-8")
        self.assertIn("install-core.ps1", source)
        self.assertIn("verify-integrity.ps1", package)
        self.assertIn("install-core.ps1", package)
        self.assertIn("Invoke-InstallerLocked", core)
        self.assertIn("cargo build --release --locked", core)
        self.assertIn("staged", transaction)
        self.assertIn("backup", transaction)

    def test_modules_loaded_by_both_cores_exist(self):
        for platform, suffix in (("mac", "sh"), ("windows", "ps1")):
            installer = ROOT / "os-scripts" / platform / "installer"
            core = (installer / "install" / f"install-core.{suffix}").read_text(encoding="utf-8")
            for relative in (f"state/state.{suffix}", f"target/preflight.{suffix}",
                             f"install/resources.{suffix}", f"global-instructions/policy.{suffix}",
                             f"transaction/transaction.{suffix}"):
                with self.subTest(platform=platform, module=relative):
                    self.assertIn(relative, core)
                    self.assertTrue((installer / relative).is_file())

    def test_installer_modules_match_current_package_and_source_inputs(self):
        for platform, target in (("mac", "macos-arm64"), ("windows", "windows-x64-msvc")):
            installer = ROOT / "os-scripts" / platform / "installer"
            expected = {(ROOT / module).relative_to(installer).as_posix() for module in PLATFORMS[target]["modules"]}
            if platform == "mac":
                expected.add("lock/native-lock.c")
            actual = {path.relative_to(installer).as_posix() for path in installer.rglob("*")
                      if not path.is_dir() or path.is_symlink()}
            self.assertEqual(expected, actual)
            self.assertTrue(all((installer / module).is_file() and not (installer / module).is_symlink()
                                for module in expected))

if __name__ == "__main__":
    unittest.main()
