from dataclasses import replace

from ..models.context import WorkflowKind
from ..models.diagnostics import Category
from ..models.provenance import Availability
from ..models.release import Credentials, PublicationStatus, VersionChange
from ..models.summary import Completeness, SummaryData, ValidationStatus as Status
from .base import normalize_base
from .diagnostics import collect, evidence_issue
from .release import normalize_candidate, normalize_publication
from .status import elapsed, job_result, measurement, outcome, validation, value

TERMINALS = {
    WorkflowKind.BRANCH: "base-validation",
    WorkflowKind.PR: "candidate-validation",
    WorkflowKind.PUBLISH: "verify-published-release",
}
CREDENTIALS_SCOPE = ("Release Admin Token Availability", "Release Administration Access",
                     "Immutable Releases Configuration")


def _terminal(name, context, needs):
    if context.kind is WorkflowKind.CREDENTIALS:
        raw = context.credentials_result
    else:
        dependency = needs.get(TERMINALS[context.kind])
        raw = dependency.get("result") if isinstance(dependency, dict) else None
    status = outcome(raw)
    return validation(name, status, issue="Missing Required Field" if status is Status.UNAVAILABLE else None)


def normalize_summary(context, generated, needs, jobs, job_sources, evidence, evidence_sources, *,
                      attempt_record=None, evidence_issues=None, version_files=None, expected_assets=(),
                      lean_version=None):
    """Normalize source-validated records keyed by logical Workflow roles."""
    kind = context.kind
    attempt_record = attempt_record or {}
    duration = elapsed(context, generated, attempt_record)
    diagnostics = []
    credentials = base = candidate = publication = None
    comparisons = ()
    rows = []
    timed_rows = []
    if not context.event or not context.ref:
        diagnostics.append(evidence_issue("Workflow Information", "Missing Required Field"))
    if kind in (WorkflowKind.PR, WorkflowKind.CREDENTIALS) and (
        not all((context.pr_number, context.pr_head_sha, context.pr_head_branch, context.pr_base_branch))
    ):
        diagnostics.append(evidence_issue("Pull Request", "Missing Required Field"))
    if duration.elapsed.availability is Availability.UNAVAILABLE:
        diagnostics.append(evidence_issue("Execution Duration", "Missing Required Field"))

    if kind is WorkflowKind.CREDENTIALS:
        formal = _terminal("Release Credentials", context, {})
        formal = replace(formal, duration=measurement(None, missing=Availability.NOT_MEASURED))
        credentials = Credentials(formal, CREDENTIALS_SCOPE)
        if not context.trusted_sha:
            diagnostics.append(evidence_issue("Trusted Workflow Commit", "Missing Required Field"))
        overview = (formal,)
    else:
        base_job = job_result("Base Validation", jobs.get("confirm-base-validation"),
                              job_sources.get("confirm-base-validation"))
        base_result = base_job
        if kind is WorkflowKind.BRANCH:
            base_result = replace(_terminal("Base Validation", context, needs), duration=base_job.duration,
                                  source=base_job.source)
            formal = base_result
        base, base_diagnostics = normalize_base(
            base_result, jobs, job_sources, evidence, evidence_sources, evidence_issues or {},
        )
        base = replace(base, lean_version=lean_version)
        diagnostics.extend(base_diagnostics)
        overview = (base_result,)
        comparisons = base.consistency
        rows.extend((*base.preflight, *base.jobs))
        timed_rows.extend(base.jobs)
        for platform in base.platforms:
            platform_rows = (*platform.cli, *platform.package, *platform.hosts, *platform.installer,
                             platform.checksum, *platform.jobs)
            rows.extend(platform_rows)
            timed_rows.extend(platform_rows)
        if kind is WorkflowKind.BRANCH and base_job.status not in (Status.UNAVAILABLE, base_result.status):
            diagnostics.append(evidence_issue("Base Validation", "Conflicting Evidence", source=base_job.source))
        if base_result.status is Status.PASSED and base.strict_gate.status not in (Status.PASSED, Status.UNAVAILABLE):
            diagnostics.append(evidence_issue("Base Validation", "Conflicting Evidence", source=base.strict_gate.source))
        if kind in (WorkflowKind.PR, WorkflowKind.PUBLISH):
            candidate_job = job_result("Release Candidate Validation", jobs.get("confirm-candidate-validation"),
                                       job_sources.get("confirm-candidate-validation"))
            candidate_result = candidate_job
            if kind is WorkflowKind.PR:
                candidate_result = replace(_terminal("Release Candidate Validation", context, needs),
                                           duration=candidate_job.duration, source=candidate_job.source)
                formal = candidate_result
            candidate = normalize_candidate(
                context, candidate_result, jobs.get("validate-candidate"), job_sources.get("validate-candidate"),
                version_files or {},
            )
            overview += (candidate_result,)
            rows.extend((candidate.validation, candidate.job))
            timed_rows.extend((candidate.job, candidate_result))
            if kind is WorkflowKind.PR and candidate_job.status not in (Status.UNAVAILABLE, candidate_result.status):
                diagnostics.append(evidence_issue("Release Candidate Validation", "Conflicting Evidence",
                                                  source=candidate_job.source))
            if candidate.validation.status is not Status.SKIPPED and (
                candidate.project.change is VersionChange.UNAVAILABLE or candidate.rust.change is VersionChange.UNAVAILABLE
                or not candidate.title or not candidate.baseline_commit
            ):
                diagnostics.append(evidence_issue("Candidate Version and Metadata", "Missing Required Field"))
            for side, label, version in (
                ("baseline", "Baseline Rust Workspace Version", candidate.rust.baseline),
                ("candidate", "Candidate Rust Workspace Version", candidate.rust.candidate),
            ):
                issue = (evidence_issues or {}).get(f"{side}-workspace-manifest")
                if issue and (candidate.validation.status is not Status.SKIPPED or issue != "Missing Required Field"):
                    diagnostics.append(evidence_issue(label, issue))
                elif version is None and (version_files or {}).get((side, "workspace-manifest")) is not None:
                    diagnostics.append(evidence_issue(label, "Invalid Evidence"))
        if kind is WorkflowKind.PUBLISH:
            publication, problems = normalize_publication(context, jobs, job_sources, evidence, evidence_sources,
                                                          expected_assets, candidate_tag=candidate.tag)
            formal = replace(_terminal("Release Publication", context, needs), duration=publication.jobs[-1].duration,
                             source=publication.jobs[-1].source)
            overview += (formal,)
            rows.extend((*publication.jobs, *publication.downloader_checks, *publication.verification_checks))
            timed_rows.extend(publication.jobs)
            terminal_job = publication.jobs[-1]
            if terminal_job.status not in (Status.UNAVAILABLE, formal.status):
                diagnostics.append(evidence_issue("Release Publication", "Conflicting Evidence", source=terminal_job.source))
            if formal.status is Status.PASSED and publication.status in (PublicationStatus.NOT_PUBLISHED,
                                                                         PublicationStatus.DRAFT):
                diagnostics.append(evidence_issue("Publication Status", "Conflicting Evidence"))
            for asset in publication.assets:
                rows.extend((asset.attestation, asset.asset, asset.integrity))
            diagnostics.extend(problems)
            terminal = needs.get("verify-published-release")
            outputs = terminal.get("outputs") if isinstance(terminal, dict) else None
            outputs = outputs if isinstance(outputs, dict) else {}
            for key, label, index, identity_fields in (
                ("release-content", "Release Content", 0, ("release-content-artifact-attempt",)),
                ("signed-assets", "Signed Assets", 3, ("artifact-attempt", "manifest_sha256")),
                ("release-verification", "Release Verification Report", 5, ("verification-artifact-key",)),
            ):
                if issue := (evidence_issues or {}).get(key):
                    # A confirmed skipped producer is not expected to create
                    # an artifact. Do not suppress invalid supplied records.
                    stage = publication.jobs[index]
                    if (stage.status is Status.SKIPPED and not stage.issue and key not in evidence
                            and evidence_sources.get(key) is None
                            and not any(outputs.get(field) not in (None, "") for field in identity_fields)
                            and issue in ("Unresolved Producer Attempt", "Missing Required Field")):
                        continue
                    diagnostics.append(evidence_issue(label, issue, source=evidence_sources.get(key)))
            if publication.status is PublicationStatus.UNAVAILABLE:
                diagnostics.append(evidence_issue("Publication Status",
                                                  (evidence_issues or {}).get("release-state", "Missing Required Field")))

        for key, job in jobs.items():
            if key not in job_sources or not isinstance(job, dict):
                continue
            for step in job.get("steps", ()) or ():
                if isinstance(step, dict) and outcome(step.get("outcome", step.get("conclusion"))) in (
                    Status.FAILED, Status.CANCELLED, Status.TIMED_OUT,
                ):
                    state = outcome(step.get("outcome", step.get("conclusion")))
                    if not any(row.source == job_sources[key] and row.status == state for row in rows):
                        rows.append(validation("Additional Workflow Step", state, source=job_sources[key]))
    # Only durations actually required by the document are checked here.
    # Preflight substeps, credentials and post-publication checks are not
    # individually timed by the contract; known skips/Not Measured remain valid.
    for row in timed_rows:
        if (row.status in (Status.PASSED, Status.FAILED, Status.CANCELLED, Status.TIMED_OUT)
                and row.duration.availability is Availability.UNAVAILABLE and not row.issue):
            diagnostics.append(evidence_issue(f"{row.name} Duration", "Missing Required Field",
                                              source=row.source, platform=row.platform, host=row.host))
    diagnostics = collect((*overview, *rows), comparisons, diagnostics)
    completeness = Completeness.INCOMPLETE if any(item.category is Category.EVIDENCE for item in diagnostics) else Completeness.COMPLETE
    return SummaryData(context, value(formal.status if formal.status is not Status.UNAVAILABLE else None, formal.source),
                       completeness, overview, duration, diagnostics, base, candidate, publication, credentials)
