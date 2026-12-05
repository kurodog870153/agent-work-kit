from ..models.provenance import Availability
from ..models.summary import ComparisonStatus, ValidationStatus
from .markdown import (ABNORMAL, PLATFORMS, Detail, artifact_rows, attempt, digest, heading, join, literal,
                       result, scope, source_link, status, table)


def evidence_section(data):
    context = data.context
    base = data.base
    platforms = base.platforms
    def producer(source, rows):
        return ("Not Executed" if source is None and all(row.status is ValidationStatus.SKIPPED for row in rows)
                else attempt(context, source))

    attempts = (
        ("Rust Producer Attempt", *(producer(platform.statistics.workspace.source or platform.binary_hashes.source,
                                             platform.rust) for platform in platforms)),
        ("Package Producer Attempt", *(producer(platform.package_producer, (*platform.hosts, *platform.installer))
                                       for platform in platforms)),
    )
    visible = join(
        f"**Strict Evidence Gate: {result(base.strict_gate)}**",
        scope("Evidence Validation Scope", base.strict_scope),
        heading(4, "Cross-platform Rust Consistency", table(("Comparison", "Result"),
                ((literal(row.name), status(row.status)) for row in base.consistency))),
        heading(4, "Evidence Provenance", table(("Producer", *PLATFORMS), attempts)),
    )
    hashes = [
        ("Workspace Test Identity Digest", *(digest(platform.statistics.digest) for platform in platforms)),
        *((f"{name.capitalize()} Binary SHA256", *(digest(dict(platform.binary_hashes.value or ()).get(name))
          for platform in platforms)) for name in ("work", "skill")),
    ]
    artifacts = artifact_rows(context, [item for platform in platforms for item in platform.artifact_sources])
    packages = [
        (f"{label} {item.host.capitalize()}", literal(item.zip_name), digest(item.zip_sha256),
         status(item.chain))
        for label, platform in zip(PLATFORMS, platforms) for item in platform.host_identity
    ]
    abnormal = (base.strict_gate.status in ABNORMAL or any(
        row.status in (ComparisonStatus.MISMATCH, ComparisonStatus.UNAVAILABLE) for row in base.consistency
    ) or any(platform.binary_hashes.availability is Availability.UNAVAILABLE
             or (platform.package_producer is None and any(
                 row.status is not ValidationStatus.SKIPPED for row in (*platform.hosts, *platform.installer)))
             or any(item.chain in (ComparisonStatus.MISMATCH, ComparisonStatus.UNAVAILABLE)
                    for item in platform.host_identity)
             for platform in platforms))
    return visible, Detail("Detailed Evidence Provenance", join(
        table(("Evidence", *PLATFORMS), hashes),
        table(("Artifact", "Producer Attempt", "Source"), artifacts) if artifacts else
        ("Artifacts: Not Executed" if all(
            row.status is ValidationStatus.SKIPPED and not row.issue
            for platform in platforms for row in (*platform.rust, *platform.hosts, *platform.installer)
        ) else "Artifacts: Unavailable"),
        table(("Host Package", "ZIP", "ZIP SHA256", "Producer → Package → Installed"), packages),
    ), len(hashes) + len(artifacts) + len(packages), source_link(context), abnormal)
