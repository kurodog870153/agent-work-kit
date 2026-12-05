"""Read publication evidence from the selected producer attempts."""
from dataclasses import replace
import re

from ..models.context import WorkflowKind
from .artifacts import package_checksums
from .jobs import producer_source
from .records import Record

MANIFEST = "SHA256SUMS.txt"
PLATFORMS = ("macos-arm64", "windows-x64-msvc")


def signed_checksums(artifacts, job, outputs, version, expected_assets):
    """Bind the signed manifest to the exact original package producers and pinned version."""
    attempt = outputs.get("artifact-attempt")
    digest = outputs.get("manifest_sha256")
    if any(value is None or value == "" for value in (attempt, outputs.get("version"), outputs.get("tag"), digest)):
        return Record(issue="Missing Required Field")
    if (not isinstance(version, str) or not re.fullmatch(r"[a-zA-Z0-9_.-]+", version)
            or outputs.get("version") != version or outputs.get("tag") != f"v{version}"
            or not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)):
        return Record(issue="Identity Mismatch")
    producer = producer_source(artifacts.context, job, attempt).value
    if producer is None:
        return Record(issue="Unresolved Producer Attempt")
    signed_source = replace(producer, artifact=f"signed-release-assets-attempt-{producer.attempt}", filename=MANIFEST)
    names = set(expected_assets) - {MANIFEST}
    if MANIFEST not in expected_assets or not names:
        return Record(issue="Missing Required Field", source=signed_source)
    signed = artifacts.read_checksums(signed_source, names=names, digest=digest)
    if signed.data is None:
        return replace(signed, source=signed_source)
    for platform in PLATFORMS:
        role = platform.split("-", 1)[0]
        # A missing forwarded output is not permission to guess from the latest Job.
        package = producer_source(artifacts.context, None, outputs.get(f"{role}-artifact-attempt"),
                                  platform=platform).value
        if package is None:
            return Record(issue="Unresolved Producer Attempt", source=signed_source)
        if package.attempt > producer.attempt:
            return Record(issue="Identity Mismatch", source=signed_source)
        package_names = {name for name in names if name.endswith(f"-{platform}.zip")}
        if not package_names:
            return Record(issue="Missing Required Field", source=signed_source)
        original = package_checksums(artifacts, package, package_names)
        if original.data is None:
            return replace(original, source=signed_source)
        if any(signed.data[name] != checksum for name, checksum in original.data.items()):
            return Record(issue="Conflicting Evidence", source=signed_source)
    return Record(data={**signed.data, MANIFEST: digest}, source=signed_source)


def release_content(artifacts, job, outputs):
    attempt = outputs.get("release-content-artifact-attempt")
    tag = outputs.get("tag")
    version = outputs.get("version")
    if not tag or not version:
        return Record(issue="Missing Required Field")
    if tag != f"v{version}":
        return Record(issue="Identity Mismatch")
    producer = producer_source(artifacts.context, job, attempt).value if attempt is not None else None
    if producer is None:
        return Record(issue="Unresolved Producer Attempt")
    source = replace(producer, artifact=f"validated-release-content-attempt-{producer.attempt}",
                     filename="release-content.json")
    return artifacts.read(source, fields={"sha": source.commit, "tag": tag})


def observed_release_verification(artifacts, needs, job, version, *, signed=None):
    if artifacts.context.kind is not WorkflowKind.PUBLISH:
        return Record(issue="Identity Mismatch")
    stage = needs.get("verify-published-release")
    outputs = stage.get("outputs") if isinstance(stage, dict) else None
    artifact_key = outputs.get("verification-artifact-key") if isinstance(outputs, dict) else None
    if not artifact_key:
        return Record(issue="Missing Required Field")
    producer = producer_source(artifacts.context, job).value
    if producer is None:
        return Record(issue="Unresolved Producer Attempt")
    if signed is not None and signed.source is not None and signed.source.attempt > producer.attempt:
        return Record(issue="Identity Mismatch", source=signed.source)
    return release_verification(artifacts, producer, artifact_key, version, signed=signed)


def release_verification(artifacts, producer, artifact_key, version, *, signed=None):
    if artifact_key not in (producer.commit, f"v{version}"):
        return Record(issue="Identity Mismatch")
    source = replace(producer, artifact=f"release-verification-{artifact_key}-attempt-{producer.attempt}",
                     filename="release-verification.json")
    record = artifacts.read(source, fields={
        "commit": source.commit, "tag": f"v{version}", "version": version,
        "run_url": f"https://github.com/{source.repository}/actions/runs/{source.run_id}",
    })
    if record.data is None:
        return record
    for field, identity_fields in (("assets", ("name",)), ("checks", ("check", "asset"))):
        items = record.data.get(field)
        if not isinstance(items, list):
            return Record(issue="Missing Required Field")
        identities = set()
        for item in items:
            if not isinstance(item, dict) or not isinstance(item.get(identity_fields[0]), str):
                return Record(issue="Invalid Evidence")
            identity = tuple(item.get(name) for name in identity_fields)
            if any(value is not None and not isinstance(value, str) for value in identity):
                return Record(issue="Invalid Evidence")
            if identity in identities:
                return Record(issue="Duplicate Evidence")
            identities.add(identity)
    if signed is not None and signed.data is not None:
        expected_assets = {item["name"]: item.get("expected_sha256") for item in record.data["assets"]}
        if any(expected_assets.get(name) != checksum for name, checksum in signed.data.items()):
            return Record(issue="Conflicting Evidence", source=record.source)
        # The renderer consumes checks as well as the asset inventory.
        for check in record.data["checks"]:
            if check["check"] in ("asset_digest", "signed_manifest_digest", "download_url_fixed",
                                  "download_url_latest"):
                name = check.get("asset")
                if name not in signed.data or check.get("expected_sha256") != signed.data[name]:
                    return Record(issue="Conflicting Evidence", source=record.source)
    return record
