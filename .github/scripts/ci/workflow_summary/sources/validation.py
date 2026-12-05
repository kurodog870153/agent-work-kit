"""Read validation artifacts using the existing producer identities."""
from dataclasses import replace

from .records import Record

from rust_validation_steps import TARGETS as PACKAGE_TARGETS


def _read_platform(artifacts, producer, artifact_kind, filename, *, attempt_field="run_attempt", **fields):
    if not producer.platform:
        return Record(issue="Missing Required Field")
    source = replace(
        producer, artifact=f"{artifact_kind}-{producer.platform}-attempt-{producer.attempt}",
        filename=filename,
    )
    return artifacts.read(source, fields={
        "commit": source.commit, "run_id": source.run_id,
        attempt_field: source.attempt, "platform": source.platform, **fields,
    })


def rust_tests(artifacts, producer):
    return _read_platform(artifacts, producer, "rust-test-results", "test-results.json",
                          checkout_commit=producer.commit, target=PACKAGE_TARGETS[producer.platform])


def binary_identity(artifacts, producer):
    from rust_validation_steps import validate_binary_identity

    record = _read_platform(artifacts, producer, "validated-binaries", "binary-identity.json",
                            attempt_field="producer_attempt", target=PACKAGE_TARGETS[producer.platform])
    if record.data is not None:
        try:
            validate_binary_identity(record.data, producer.platform, producer.commit,
                                     str(producer.run_id), str(producer.attempt))
        except (ValueError, TypeError, KeyError, AttributeError):
            return Record(issue="Invalid Evidence", source=record.source)
    return record


def binary_simulation(artifacts, producer, identity):
    """Read the standalone report or the same producer's validated embedded report."""
    from rust_validation_evidence import complete_host_simulation

    standalone = Record(issue="Missing Evidence File")
    if producer is not None:
        source = replace(producer, artifact=f"rust-binary-host-simulation-{producer.platform}-attempt-{producer.attempt}",
                         filename="binary-host-simulation.json")
        # This existing report has no run/commit fields of its own. Its envelope
        # is the exact run/attempt/platform artifact, not fabricated payload fields.
        standalone = artifacts.read(source, fields={})
    embedded = identity.data["simulation"] if identity.data is not None else None
    if standalone.data is not None:
        if not complete_host_simulation(standalone.data):
            return Record(issue="Invalid Evidence", source=standalone.source)
        if identity.data is not None:
            if (identity.source.attempt != standalone.source.attempt
                    or embedded != standalone.data):
                return Record(issue="Conflicting Evidence", source=standalone.source)
        return Record(data={"status": "passed"}, source=standalone.source)
    if embedded is not None and standalone.issue == "Missing Evidence File":
        return Record(data={"status": "passed"}, source=identity.source)
    # A transport failure does not invalidate the embedded report, but is
    # reported as an evidence issue; malformed/conflicting data never falls back.
    if embedded is not None and standalone.issue == "Source Access Failure":
        return Record(data={"status": "passed"}, issue=standalone.issue, source=identity.source)
    return standalone if producer is not None else Record(issue=identity.issue or "Unresolved Producer Attempt")


def package_phase(artifacts, producer, phase):
    return _read_platform(artifacts, producer, "package-validation", f"{phase}.json", phase=phase)


def package_filename(version, host, platform):
    return f"agent-work-kit-v{version}-{host}-{platform}.zip"


def package_metadata(artifacts, producer, version):
    target = PACKAGE_TARGETS.get(producer.platform)
    if not target or producer.host not in ("codex", "claude") or not version:
        return Record(issue="Missing Required Field")
    source = replace(
        producer, artifact=f"validated-packages-{producer.platform}-attempt-{producer.attempt}",
        filename=package_filename(version, producer.host, producer.platform),
    )
    return artifacts.read(source, zip_member="release-info.json", fields={
        "commit": source.commit, "host": source.host, "target": target,
        "version": version, "tag": f"v{version}",
    })


def installed_host(artifacts, producer, rust_producer, identity, version):
    if not producer.host or not version:
        return Record(issue="Missing Required Field")
    record = _read_platform(
        artifacts, producer, "installed-host-simulation", f"{producer.host}-{producer.platform}.json",
        host=producer.host, version=version,
    )
    if record.data is None:
        return record
    if rust_producer is None or identity.data is None:
        # Only an observed failure can survive absence of the binary identity.
        if producer.observed_only and record.data.get("status") in ("failed", "timed_out", "cancelled"):
            return record
        return Record(issue="Missing Required Field", source=record.source)
    if ((producer.repository, producer.run_id, producer.commit, producer.platform) !=
            (rust_producer.repository, rust_producer.run_id, rust_producer.commit, rust_producer.platform)
            or rust_producer.attempt > producer.attempt
            or str(identity.data.get("producer_attempt")) != str(rust_producer.attempt)):
        return Record(issue="Identity Mismatch", source=record.source)
    digest = identity.data.get("sha256")
    if not isinstance(digest, dict) or not digest:
        return Record(issue="Missing Required Field", source=record.source)
    if (str(record.data.get("producer_attempt")) != str(rust_producer.attempt)
            or record.data.get("binary_sha256") != digest):
        return Record(issue="Identity Mismatch", source=record.source)
    if record.data.get("status") == "passed":
        from rust_validation_evidence import complete_host_simulation

        simulation = record.data.get("simulation")
        if (not complete_host_simulation(simulation, "installed")
                or simulation.get("binary_sha256") != digest
                or str(simulation.get("producer_attempt")) != str(rust_producer.attempt)):
            return Record(issue="Invalid Evidence", source=record.source)
    return record
