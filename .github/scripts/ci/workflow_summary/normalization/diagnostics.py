from ..models.diagnostics import Category, Diagnostic
from ..models.summary import ComparisonStatus, ValidationStatus

EVIDENCE_REASONS = {
    "Missing Job Record", "Missing Step Record", "Missing Artifact", "Missing Evidence File",
    "Missing Required Field", "Invalid Evidence", "Identity Mismatch", "Duplicate Evidence",
    "Conflicting Evidence", "Unresolved Producer Attempt", "Source Access Failure",
}


def evidence_issue(scope, reason, *, source=None, platform=None, host=None):
    return Diagnostic(Category.EVIDENCE, scope, reason if reason in EVIDENCE_REASONS else "Invalid Evidence",
                      source, platform, host)


def collect(rows, comparisons=(), additional=()):
    items = list(additional)
    for row in rows:
        if row.issue:
            items.append(evidence_issue(row.name, row.issue, source=row.source, platform=row.platform, host=row.host))
        if row.status in (ValidationStatus.FAILED, ValidationStatus.CANCELLED, ValidationStatus.TIMED_OUT):
            items.append(Diagnostic(Category.FAILURE, row.name, row.status.value, row.source, row.platform, row.host))
        if row.reason:
            items.append(Diagnostic(Category.ENVIRONMENT, row.name, row.reason, row.source, row.platform, row.host))
    for item in comparisons:
        if item.status is ComparisonStatus.MISMATCH:
            items.append(Diagnostic(Category.CONSISTENCY, item.name, "Cross-platform values differ", item.left))
        if item.different_outcomes:
            items.append(Diagnostic(Category.CONSISTENCY, "Workspace Test Outcomes",
                                    "Common test identities have different outcomes", item.left))
    return tuple(dict.fromkeys(items))
