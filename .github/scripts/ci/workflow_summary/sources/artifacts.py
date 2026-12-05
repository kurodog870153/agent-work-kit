import re
import subprocess
import tempfile
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from zipfile import BadZipFile, ZipFile

from .records import DuplicateRecord, Record, json_object, validate_record


def _decode(payload):
    try:
        return Record(data=json_object(payload))
    except DuplicateRecord:
        return Record(issue="Duplicate Evidence")
    except ValueError:
        return Record(issue="Invalid Evidence")


def _read_manifest(path):
    if path.stat().st_size > 64 * 1024:
        return Record(issue="Invalid Evidence")
    return Record(data=path.read_bytes())


def checksum_entries(record, names, digest=None):
    if record.data is None:
        return record
    payload = record.data
    if digest is not None and sha256(payload).hexdigest() != digest:
        return Record(issue="Identity Mismatch")
    if not payload.endswith(b"\n"):
        return Record(issue="Invalid Evidence")
    entries = {}
    for line in payload[:-1].split(b"\n"):
        match = re.fullmatch(rb"([0-9a-f]{64})  ([a-zA-Z0-9_.-]+)", line)
        if not match:
            return Record(issue="Invalid Evidence")
        checksum, name = (part.decode("ascii") for part in match.groups())
        if name in entries:
            return Record(issue="Duplicate Evidence")
        entries[name] = checksum
    if entries.keys() != names:
        return Record(issue="Identity Mismatch")
    return Record(data=entries, source=record.source)


def package_checksums(artifacts, producer, names):
    source = replace(producer, artifact=f"checksums-validated-packages-{producer.platform}-attempt-{producer.attempt}",
                     filename="SHA256SUMS.txt")
    return artifacts.read_checksums(source, names=names)


def zip_metadata(path, member):
    try:
        with ZipFile(path) as archive:
            matches = [info for info in archive.infolist() if info.filename == member]
            if len(matches) > 1:
                return Record(issue="Duplicate Evidence")
            if not matches:
                return Record(issue="Missing Evidence File")
            info = matches[0]
            if info.file_size > 1024 * 1024:
                return Record(issue="Invalid Evidence")
            return _decode(archive.read(info))
    except (OSError, BadZipFile, RuntimeError, ValueError):
        return Record(issue="Invalid Evidence")


class Artifacts:
    def __init__(self, context):
        self.context = context
        self.records = {}
        self.directory = None

    def __enter__(self):
        self.directory = tempfile.TemporaryDirectory()
        return self

    def __exit__(self, *exception):
        self.directory.cleanup()
        self.directory = None
        self.records.clear()

    def read(self, source, *, fields, zip_member=None):
        """Read a producer record using the field names of its existing contract."""
        return replace(validate_record(self._read(source, zip_member), fields), source=source)

    def read_checksums(self, source, *, names, digest=None):
        raw = self._read(source, manifest=True)
        if raw.data is None:
            return replace(raw, source=source)
        parsed = self.records[source.artifact][2]
        key = (source.filename, "checksum-entries", frozenset(names), digest)
        if key not in parsed:
            parsed[key] = checksum_entries(raw, names, digest)
        return replace(parsed[key], source=source)

    def _read(self, source, zip_member=None, *, manifest=False):
        context = self.context
        if (source.repository != context.repository or source.run_id != context.run_id
                or source.commit != context.commit or not 1 <= source.attempt <= context.attempt
                or not source.artifact or not re.fullmatch(r"[a-zA-Z0-9_.-]+", source.artifact)
                or not source.artifact.endswith(f"-attempt-{source.attempt}")
                or not source.filename or not re.fullmatch(r"[a-zA-Z0-9_.-]+", source.filename)):
            return Record(issue="Identity Mismatch")
        artifact = source.artifact
        record_key = (source.filename, zip_member, manifest)
        if artifact not in self.records:
            directory = Path(self.directory.name) / str(len(self.records))
            directory.mkdir()
            try:
                subprocess.run(
                    ["gh", "run", "download", str(context.run_id), "--repo", context.repository,
                     "--name", artifact, "--dir", str(directory)],
                    capture_output=True, check=True, timeout=60,
                )
                issue = None
            except (OSError, subprocess.SubprocessError):
                issue = "Source Access Failure"
            self.records[artifact] = (directory, issue, {})
        directory, issue, parsed = self.records[artifact]
        if issue:
            return Record(issue=issue)
        if record_key not in parsed:
            matches = [path for path in directory.rglob(source.filename) if path.is_file() and not path.is_symlink()]
            if len(matches) > 1:
                record = Record(issue="Duplicate Evidence")
            elif not matches:
                record = Record(issue="Missing Evidence File")
            elif zip_member is not None:
                record = zip_metadata(matches[0], zip_member)
            else:
                try:
                    record = _read_manifest(matches[0]) if manifest else _decode(matches[0].read_bytes())
                except OSError:
                    record = Record(issue="Source Access Failure")
            parsed[record_key] = record
        return parsed[record_key]
