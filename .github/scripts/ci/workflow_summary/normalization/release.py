import re
import tomllib

from ..models.diagnostics import Category, Diagnostic
from ..models.provenance import Availability
from ..models.release import Candidate, Publication, ReleaseAsset, VerificationCount, Version, VersionChange
from ..models.summary import ComparisonStatus, PublicationStatus, ValidationStatus as Status
from .diagnostics import evidence_issue
from .status import job_result, measurement, outcome, step_result, validation, value

CANDIDATE_SCOPE = ("Candidate Source Identity", "Version Guard", "Rust Workspace Integrity",
                   "Release Version Availability", "Release Metadata Validation", "Release Baseline Validation")
PUBLICATION_JOBS = (
    ("Release Content Preparation", "prepare-release-content"),
    ("Release Tag Creation", "create-release-tag"),
    ("Release Publication Validation", "validate-release-publication"),
    ("Asset Verification and Attestation", "verify-and-attest-release-assets"),
    ("Release Publication", "prepare-and-publish-release"),
    ("Post-publication Verification", "verify-published-release"),
)
PRERELEASE_ID = r"(?:0|[1-9][0-9]*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*)"
VERSION = re.compile(
    r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    rf"(?:-({PRERELEASE_ID}(?:\.{PRERELEASE_ID})*))?(?:\+([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*))?"
)
DIGEST = re.compile(r"[0-9a-f]{64}")


def version_change(baseline, candidate):
    left = VERSION.fullmatch(baseline) if isinstance(baseline, str) else None
    right = VERSION.fullmatch(candidate) if isinstance(candidate, str) else None
    change = VersionChange.UNAVAILABLE
    if left and right:
        if baseline == candidate:
            change = VersionChange.UNCHANGED
        else:
            change = VersionChange.OTHER
            for index, field in enumerate((VersionChange.MAJOR, VersionChange.MINOR, VersionChange.PATCH), 1):
                if left[index] != right[index]:
                    change = field if int(right[index]) > int(left[index]) else VersionChange.OTHER
                    break
            else:
                if left[4] != right[4]:
                    change = VersionChange.PRERELEASE
    return Version(baseline if left else None, candidate if right else None, change)


def _rust_version(raw):
    if not isinstance(raw, str):
        return None
    try:
        return tomllib.loads(raw)["workspace"]["package"]["version"]
    except (KeyError, TypeError, tomllib.TOMLDecodeError):
        return None


def normalize_candidate(context, result, job, source, files):
    def text_at(which, path):
        raw = files.get((which, path))
        return raw.strip() if isinstance(raw, str) else None

    project = version_change(text_at("baseline", "VERSION"), text_at("candidate", "VERSION"))
    rust = version_change(_rust_version(text_at("baseline", "workspace-manifest")),
                          _rust_version(text_at("candidate", "workspace-manifest")))
    tag = f"v{project.candidate}" if project.candidate else None
    path = f".github/release-metadata/{tag}.md" if tag else None
    metadata = text_at("candidate", path) if path else None
    match = re.match(r"---\ntitle: ([^\r\n]+)\n---(?:\n|$)", metadata) if metadata else None
    title = match[1] if match and match[1].startswith(f"{tag} — ") else None
    row = step_result("Validate candidate version, availability and metadata", job,
                      "Validate candidate version, availability and metadata", source)
    return Candidate(result, row, job_result("Candidate Validation Job", job, source),
                     CANDIDATE_SCOPE, context.version_baseline_sha, project, rust, tag, path, title)


def _observed_check(label, check, source, *, applicable=True, not_executed=False):
    if not applicable:
        return validation(label, Status.NOT_APPLICABLE)
    if check is None and not_executed:
        return validation(label, Status.SKIPPED, source=source)
    state = outcome(check.get("status")) if check else Status.UNAVAILABLE
    return validation(label, state, source=source,
                      issue="Missing Evidence File" if check is None else
                      "Invalid Evidence" if state is Status.UNAVAILABLE else None,
                      duration=measurement(None, source, missing=Availability.NOT_MEASURED)
                      if state is not Status.UNAVAILABLE else None)


def _summary_count(states, expected, source, *, not_executed=False):
    if not states or not expected:
        return value(None, source, missing=Availability.NOT_EXECUTED if not_executed else Availability.UNAVAILABLE)
    return value(VerificationCount(len(states), sum(states), expected), source)


def _declared_digest(raw):
    return raw if isinstance(raw, str) and DIGEST.fullmatch(raw) else None


def normalize_publication(context, jobs, job_sources, evidence, sources, expected_assets, *, candidate_tag=None):
    stages = tuple(job_result(label, jobs.get(key), job_sources.get(key)) for label, key in PUBLICATION_JOBS)
    content = evidence.get("release-content") or {}
    report = evidence.get("release-verification") or {}
    request = evidence.get("release-state") or {}
    source = sources.get("release-verification")
    diagnostics = []
    expected = set(expected_assets)
    declared_tag = report.get("tag", content.get("tag"))
    if content.get("tag") and report.get("tag") and content["tag"] != report["tag"]:
        diagnostics.append(evidence_issue("Release Tag", "Conflicting Evidence", source=source))
        declared_tag = None
    publication_state, url = PublicationStatus.UNAVAILABLE, None
    # The candidate and the verification report both declare the expected tag.
    # Neither declaration proves that tag creation actually ran.
    lookup_tag = declared_tag or candidate_tag
    if declared_tag and candidate_tag and declared_tag != candidate_tag:
        diagnostics.append(evidence_issue("Release Tag", "Identity Mismatch", source=source))
        lookup_tag = None
    tag = lookup_tag if stages[1].status is Status.PASSED and not stages[1].issue else None
    availability = step_result("Validate candidate version, availability and metadata", jobs.get("validate-candidate"),
                               "Validate candidate version, availability and metadata", job_sources.get("validate-candidate"))
    if lookup_tag and request.get("tag_name") == lookup_tag:
        if request.get("listed") is False and "draft" not in request:
            publish_job = jobs.get("prepare-and-publish-release")
            draft = step_result("Create draft with all assets", publish_job, "Create draft with all assets",
                                job_sources.get("prepare-and-publish-release"))
            publish = step_result("Publish verified draft", publish_job, "Publish verified draft",
                                  job_sources.get("prepare-and-publish-release"))
            # GitHub's read-only listing can omit drafts. Only a first attempt
            # with confirmed non-execution establishes that this run made none.
            # Re-runs can retain a prior draft; failed publication can have side effects.
            if (draft.status is Status.PASSED and not draft.issue
                    and publish.status is Status.SKIPPED and not publish.issue):
                publication_state = PublicationStatus.DRAFT
                tag = lookup_tag
            elif (context.attempt == 1 and draft.status is Status.SKIPPED and not draft.issue
                  and publish.status is Status.SKIPPED and not publish.issue
                  and availability.status is Status.PASSED and not availability.issue):
                publication_state = PublicationStatus.NOT_PUBLISHED
            elif publish.status is Status.PASSED:
                diagnostics.append(evidence_issue("Publication Status", "Conflicting Evidence",
                                                  source=publish.source))
        elif request.get("listed") is not False and type(request.get("draft")) is bool:
            publication_state = PublicationStatus.DRAFT if request["draft"] else PublicationStatus.PUBLISHED
            candidate_url = f"https://github.com/{context.repository}/releases/tag/{lookup_tag}"
            tag = lookup_tag
            if request.get("html_url") == candidate_url:
                url = candidate_url
            else:
                diagnostics.append(evidence_issue("Release URL", "Missing Required Field" if
                                                  not request.get("html_url") else "Identity Mismatch"))
    indexed = {}
    checks = report.get("checks", ())
    if not isinstance(checks, (list, tuple)):
        diagnostics.append(evidence_issue("Release Checks", "Invalid Evidence", source=source))
        checks = ()
    for item in checks:
        if not isinstance(item, dict) or not isinstance(item.get("check"), str):
            diagnostics.append(evidence_issue("Release Checks", "Invalid Evidence", source=source))
            continue
        asset = item.get("asset")
        if asset is not None and not isinstance(asset, str):
            diagnostics.append(evidence_issue("Release Checks", "Invalid Evidence", source=source))
            continue
        key = (item["check"], asset)
        if key in indexed:
            indexed[key] = None
            diagnostics.append(evidence_issue("Release Checks", "Duplicate Evidence", source=source))
        else:
            indexed[key] = item
    stage_record = report.get("stages")
    verification_step = step_result("Verify downloaded published assets", jobs.get("verify-published-release"),
                                    "Verify downloaded published assets", job_sources.get("verify-published-release"))
    not_executed = verification_step.status is Status.SKIPPED and not verification_step.issue
    if isinstance(stage_record, dict) and "post_publish_verify" in stage_record:
        report_status = outcome(stage_record["post_publish_verify"])
        if verification_step.status not in (Status.UNAVAILABLE, report_status):
            diagnostics.append(evidence_issue("Post-publication Verification", "Conflicting Evidence", source=source))
        if report_status is not Status.SKIPPED:
            not_executed = False
    if not_executed and indexed:
        diagnostics.append(evidence_issue("Post-publication Verification", "Conflicting Evidence", source=source))
        not_executed = False
    assets, digest_results, attestations = [], [], []
    for name in sorted(expected):
        check = indexed.get(("asset_digest", name))
        wanted = _declared_digest(check.get("expected_sha256")) if check else None
        actual = _declared_digest(check.get("actual_sha256")) if check else None
        observed = outcome(check.get("status")) if check else Status.UNAVAILABLE
        digest_state = ComparisonStatus.NOT_EXECUTED if check is None and not_executed else ComparisonStatus.UNAVAILABLE
        if wanted and actual and observed in (Status.PASSED, Status.FAILED):
            matches = wanted == actual
            if matches != (observed is Status.PASSED):
                diagnostics.append(evidence_issue("Asset Digest", "Conflicting Evidence", source=source))
            else:
                digest_state = ComparisonStatus.MATCHED if matches else ComparisonStatus.MISMATCH
                digest_results.append(matches)
        elif observed is Status.FAILED and wanted and check.get("actual_sha256") is None:
            digest_state = ComparisonStatus.MISMATCH
            digest_results.append(False)
        if digest_state is ComparisonStatus.MISMATCH:
            diagnostics.append(Diagnostic(Category.CONSISTENCY, name, "Asset digest differs", source))
        if digest_state is ComparisonStatus.UNAVAILABLE:
            diagnostics.append(evidence_issue("Asset Digest", "Missing Required Field", source=source))
        attestation = _observed_check(f"{name} Attestation", indexed.get(("attestation", name)), source,
                                      not_executed=not_executed)
        if attestation.status in (Status.PASSED, Status.FAILED):
            attestations.append(attestation.status is Status.PASSED)
        assets.append(ReleaseAsset(
            name, digest_state, attestation,
            _observed_check(f"{name} Release Asset", indexed.get(("release_asset", name)), source,
                            not_executed=not_executed),
            _observed_check(f"{name} ZIP Integrity", indexed.get(("zip_integrity", name)), source,
                            applicable=name.endswith(".zip"), not_executed=not_executed), wanted, actual,
        ))
    downloader_names = sorted(name for name in expected if name.endswith((".bat", ".command")))
    downloader = tuple(_observed_check(f"{name} {channel} URL", indexed.get((f"download_url_{channel}", name)), source,
                                       not_executed=not_executed)
                       for name in downloader_names for channel in ("fixed", "latest"))
    post = tuple(_observed_check(label, indexed.get((key, asset)), source, not_executed=not_executed)
                 for label, key, asset in (
        ("Published Source Identity", "published_identity", None),
        ("Signed Manifest Digest", "signed_manifest_digest", "SHA256SUMS.txt"),
        ("Published Asset Download", "download", None),
        ("Published Asset Set", "published_assets", None),
        ("Release Verification", "release", None),
    ))
    download_results = [row.status is Status.PASSED for row in downloader
                        if row.status in (Status.PASSED, Status.FAILED)]
    failures = report.get("failure_reasons")
    failure_count = None
    report_skipped = stages[-1].status is Status.SKIPPED and not stages[-1].issue and not report
    if isinstance(failures, list) and all(isinstance(item, str) and item.strip() for item in failures):
        if len(set(failures)) == len(failures):
            failure_count = len(failures)
        else:
            diagnostics.append(evidence_issue("Failure Records", "Duplicate Evidence", source=source))
    elif failures is not None:
        diagnostics.append(evidence_issue("Failure Records", "Invalid Evidence", source=source))
    elif not report_skipped:
        diagnostics.append(evidence_issue("Failure Records", "Missing Required Field", source=source))
    if not expected:
        diagnostics.append(evidence_issue("Expected Release Assets", "Missing Required Field", source=source))
    content_sources = ()
    baseline = content.get("baseline_tag") or content.get("baseline_label")
    baseline = baseline if isinstance(baseline, str) and baseline.strip() else None
    commits = content.get("commits")
    commits = commits if type(commits) is int and commits >= 0 else None
    if content or stages[0].status is Status.PASSED:
        for label, field in (("Published Release Baseline", baseline), ("Included Commits", commits)):
            if field is None:
                diagnostics.append(evidence_issue(label, "Missing Required Field",
                                                  source=sources.get("release-content")))
    if content:
        declarations = content.get("sources")
        metadata_path = f".github/release-metadata/{declared_tag}.md"
        if (declared_tag and isinstance(declarations, dict) and set(declarations) == {"title", "description"}
                and all(isinstance(path, str) and path.replace("\\", "/") == metadata_path
                        for path in declarations.values())):
            content_sources = ("metadata",)
        else:
            diagnostics.append(evidence_issue("Release Content Source", "Invalid Evidence",
                                              source=sources.get("release-content")))
    return Publication(
        publication_state, stages, tuple(assets), downloader, post,
        _summary_count(digest_results, len(expected), source, not_executed=not_executed),
        _summary_count(attestations, len(expected), source, not_executed=not_executed),
        _summary_count(download_results, len(downloader), source, not_executed=not_executed),
        value(failure_count, source, missing=Availability.NOT_EXECUTED if report_skipped else Availability.UNAVAILABLE),
        tag if isinstance(tag, str) else None, baseline, commits,
        content_sources,
        url, sources.get("release-content"), sources.get("signed-assets"), source,
    ), diagnostics
