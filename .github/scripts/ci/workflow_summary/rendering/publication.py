from ..models.summary import ValidationStatus
from .markdown import (ABNORMAL, UNAVAILABLE, Detail, artifact_rows, attempt, digest, display, heading, join,
                       literal, number, release_link, result, results, source_link, status, table)


def _count(item):
    text = f"{item.passed}/{item.expected}"
    if item.observed != item.expected or item.passed != item.observed:
        text += f" ({item.passed} passed, {item.observed - item.passed} failed, {item.expected - item.observed} unavailable)"
    return text


def _comparison(row):
    return {
        ValidationStatus.PASSED: "Matched",
        ValidationStatus.FAILED: "Mismatch",
        ValidationStatus.SKIPPED: "Not Executed",
    }.get(row.status, result(row))


def publication_section(data, index):
    item, context = data.publication, data.context
    sources = (item.content_source, item.signed_source, item.verification_source)
    link = release_link(context, item.tag, item.url)
    content_skipped = item.jobs[0].status is ValidationStatus.SKIPPED and not item.jobs[0].issue
    fields = [
        ("Release Tag", literal(item.tag)),
        ("Published Release Baseline", "Not Executed" if content_skipped and item.baseline is None else literal(item.baseline)),
        ("Included Commits", "Not Executed" if content_skipped and item.included_commits is None else number(item.included_commits)),
        ("Publication Status", status(item.status)),
    ]
    if link != UNAVAILABLE:
        fields.append(("Release URL", link))
    fields.append(("Release Content Source", ", ".join(map(literal, item.sources)) or
                   ("Not Executed" if content_skipped else UNAVAILABLE)))
    visible = join(
        heading(3, f"{index}.1 Release Information", table(("Field", "Value"), fields)),
        heading(3, f"{index}.2 Publication Validation", results(item.jobs)),
        heading(3, f"{index}.3 Verification Statistics", join(
            table(("Verification", "Result"), (
                ("Asset Digest Matches", display(item.digest_matches, _count)),
                ("Attestations Verified", display(item.attestations, _count)),
                ("Downloader URLs Verified", display(item.downloader_urls, _count)),
                ("Failure Records", display(item.failure_records, number)),
            ), numeric=(1,)),
            table(("Evidence Producer", "Attempt"),
                  ((label, "Not Executed" if source is None and item.jobs[index].status is ValidationStatus.SKIPPED
                    and not item.jobs[index].issue else attempt(context, source))
                   for label, source, index in zip(("Release Content", "Signed Assets", "Release Verification"),
                                                   sources, (0, 3, 5))), numeric=(1,)),
        )),
    )
    assets = tuple(sorted(item.assets, key=lambda asset: (
        next((index for index, suffix in enumerate(("-codex-macos-arm64.zip", "-claude-macos-arm64.zip",
            "-codex-windows-x64-msvc.zip", "-claude-windows-x64-msvc.zip", ".command", ".bat"))
             if asset.name.endswith(suffix)), 6), asset.name)))
    checks = item.downloader_checks
    downloaders = tuple((label, *(
        next((_comparison(row) for row in checks if row.name.endswith(f"{suffix} {channel} URL")), UNAVAILABLE)
        for channel in ("fixed", "latest"))) for label, suffix in (("macOS", ".command"), ("Windows", ".bat")))
    artifacts = artifact_rows(context, sources)
    detail = Detail("Detailed Release Verification", join(
        heading(4, "Published Asset Verification", table(("Asset", "SHA256", "Attestation", "Release Asset", "ZIP Integrity"),
                ((literal(asset.name), status(asset.digest), result(asset.attestation), result(asset.asset),
                  result(asset.integrity)) for asset in assets)) if assets else UNAVAILABLE),
        heading(4, "Downloader URL Verification", table(("Platform", "Fixed Version", "Latest"), downloaders)),
        heading(4, "Post-publication Verification", table(("Validation", "Result"), (
            (literal(row.name), _comparison(row) if row.name == "Signed Manifest Digest" else result(row))
            for row in item.verification_checks
        ))),
        heading(4, "Detailed Release Evidence", join(
            table(("Artifact", "Attempt", "Source"), artifacts) if artifacts else "Artifacts: Unavailable",
            table(("Asset", "Expected SHA256", "Actual SHA256"),
                  ((literal(asset.name), digest(asset.expected_sha256), digest(asset.actual_sha256)) for asset in assets))
            if assets else "Asset digests: Unavailable",
        )),
    ), len(assets) * 2 + len(downloaders) + len(item.verification_checks) + len(artifacts), source_link(context),
        any(row.status in ABNORMAL for row in (*item.jobs[3:], *checks, *item.verification_checks))
        or any(asset.digest.value in ("mismatch", "unavailable") or any(row.status in ABNORMAL for row in
               (asset.attestation, asset.asset, asset.integrity)) for asset in assets)
        or any(source is None and (item.jobs[index].status is not ValidationStatus.SKIPPED or item.jobs[index].issue)
               for source, index in zip(sources, (0, 3, 5))) or bool(item.failure_records.value))
    return [visible, detail]
