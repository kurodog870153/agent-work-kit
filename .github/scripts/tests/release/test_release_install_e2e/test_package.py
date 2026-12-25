"""Release ZIP checksum and metadata."""

import hashlib
import http.client
import json
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from contextlib import ExitStack

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "common"))
from downloader_server import start_server
from release_install_e2e.package import verify_download_identity
from release_package_integrity import read_outer_checksums


class PackageTests(unittest.TestCase):
    def test_downloader_server_exposes_only_the_selected_release_assets(self):
        with tempfile.TemporaryDirectory() as directory, ExitStack() as cleanup:
            root = Path(directory)
            dist = root / "dist"
            dist.mkdir()
            selected = dist / "codex.zip"
            selected.write_bytes(b"package bytes")
            (dist / "claude.zip").write_bytes(b"other package")
            checksums = dist / "SHA256SUMS.txt"
            checksums.write_bytes(b"checksum bytes")
            urls = {"/v1.2.3/SHA256SUMS.txt": checksums, "/v1.2.3/codex.zip": selected}
            server = start_server(root, selected.name, cleanup.callback, assets=urls)
            client = http.client.HTTPConnection("127.0.0.1", server.server_port, timeout=5)
            cleanup.callback(client.close)
            requests = [
                ("GET", "/v1.2.3/SHA256SUMS.txt", 200, b"checksum bytes"),
                ("GET", "/v1.2.3/codex.zip", 200, b"package bytes"),
                ("GET", "/v1.2.3/claude.zip", 404, None),
                ("GET", "/v1.2.4/codex.zip", 404, None),
                ("GET", "/v1.2.3/../dist/codex.zip", 404, None),
                ("HEAD", "/v1.2.3/codex.zip", 404, None),
            ]
            for method, url, status, data in requests:
                client.request(method, url)
                response = client.getresponse()
                self.assertEqual(response.status, status)
                body = response.read()
                if data is not None:
                    self.assertEqual(body, data)
            self.assertEqual(server.request_log, [(method, url, status) for method, url, status, _ in requests])

    def test_outer_digest_and_runner_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "agent-work-kit-v1.2.3-codex-macos-arm64.zip"
            checksums = root / "SHA256SUMS.txt"
            environment = {field: "value" for field in (
                "runner_os", "cpu_architecture", "runner_image_name", "runner_image_version",
                "os_name", "os_version", "os_build",
            )}
            environment["runner_label"] = "macos-latest"
            with zipfile.ZipFile(archive, "w") as stream:
                stream.writestr("release-info.json", json.dumps({"host": "codex", "target": "aarch64-apple-darwin",
                                                                "version": "1.2.3", "tested_environment": environment}))
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            checksums.write_text(f"{digest}  {archive.name}\n", encoding="ascii")
            verify_download_identity(archive, read_outer_checksums(checksums), "macos-arm64")
            checksums.write_text(f"{'0' * 64}  {archive.name}\n", encoding="ascii")
            with self.assertRaisesRegex(ValueError, "digest"):
                verify_download_identity(archive, read_outer_checksums(checksums), "macos-arm64")
            checksums.write_text(f"{digest}  {archive.name}\n", encoding="ascii")
            with self.assertRaisesRegex(ValueError, "identity"):
                verify_download_identity(archive, read_outer_checksums(checksums), "windows-x64-msvc")
            environment["runner_label"] = "windows-latest"
            with zipfile.ZipFile(archive, "w") as stream:
                stream.writestr("release-info.json", json.dumps({"host": "codex", "target": "aarch64-apple-darwin",
                                                                "version": "1.2.3", "tested_environment": environment}))
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            checksums.write_text(f"{digest}  {archive.name}\n", encoding="ascii")
            with self.assertRaisesRegex(ValueError, "runner label"):
                verify_download_identity(archive, read_outer_checksums(checksums), "macos-arm64")
