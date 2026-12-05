from collections import defaultdict

from ..models.context import WorkflowKind
from ..models.diagnostics import Category
from .markdown import UNAVAILABLE, Detail, attempt, heading, join, literal, source_link


VISIBLE_LIMIT = 5
REASONS = {
    "failed": "Failed", "cancelled": "Cancelled", "timed_out": "Timed out",
    "Missing Job Record": "Missing Job Record", "Missing Step Record": "Missing Step Record",
    "Missing Artifact": "Missing Artifact", "Missing Evidence File": "Missing Evidence File",
    "Missing Required Field": "Missing Required Field", "Invalid Evidence": "Invalid Evidence",
    "Identity Mismatch": "Identity Mismatch", "Duplicate Evidence": "Duplicate Evidence",
    "Conflicting Evidence": "Conflicting Evidence", "Unresolved Producer Attempt": "Unresolved Producer Attempt",
    "Source Access Failure": "Source Access Failure", "Cross-platform values differ": "Cross-platform values differ",
    "Host metadata differs": "Host metadata differs",
    "Common test identities have different outcomes": "Common test identities have different outcomes",
    "No separate Home volume available.": "Skipped — No separate Home volume available.",
}
PLATFORM_NAMES = {"macos-arm64": "macOS", "windows-x64-msvc": "Windows"}
HOST_NAMES = {"codex": "Codex", "claude": "Claude"}


def diagnostics_section(data, index):
    context = data.context
    groups = defaultdict(list)
    for item in dict.fromkeys(data.diagnostics):
        groups[item.category].append(item)

    def record(item):
        credentials = context.kind is WorkflowKind.CREDENTIALS
        label = " ".join(filter(None, (PLATFORM_NAMES.get(item.platform), HOST_NAMES.get(item.host), literal(item.scope))))
        reason = REASONS.get(item.reason, "Details unavailable")
        source = item.source
        origin = source_link(context, source, job=not credentials)
        observed_attempt = attempt(context, source)
        if not credentials and observed_attempt != UNAVAILABLE:
            artifact = f"{literal(source.artifact)}, " if source.artifact else ""
            origin = f"{artifact}Attempt {observed_attempt} · {origin}"
        return f"{label}: {reason} — {origin}"

    visible, extra = [], []
    count = 0
    for category in Category:
        items = groups[category]
        if not items:
            continue
        title = f"{category.value} ({len(items)})"
        visible.append(heading(3, title, join(*(record(item) for item in items[:VISIBLE_LIMIT]))))
        if len(items) > VISIBLE_LIMIT:
            extra.append(heading(4, title, join(*(record(item) for item in items[VISIBLE_LIMIT:]))))
            count += len(items) - VISIBLE_LIMIT
    if data.base:
        for comparison in data.base.consistency:
            for title, identities, source in (
                ("macOS only", comparison.only_left, comparison.left),
                ("Windows only", comparison.only_right, comparison.right),
                ("Different outcomes", comparison.different_outcomes, comparison.left),
            ):
                if identities:
                    links = source_link(context, source)
                    if title == "Different outcomes":
                        links += " / " + source_link(context, comparison.right)
                    extra.append(heading(4, f"{title} ({len(identities)})", join(
                        links, "\n".join(f"- {literal(identity)}" for identity in identities))))
                    count += len(identities)
    return [join(*visible), *([Detail("Detailed Diagnostics", join(*extra), count, source_link(context))] if extra else [])]
