from ..models.context import WorkflowKind
from ..models.summary import SummaryData
from . import base, candidate, credentials, diagnostics, duration, environment, publication, statistics
from .markdown import Detail, UNAVAILABLE, heading, join, result, results, table
from .overview import workflow_information


TITLES = {
    WorkflowKind.BRANCH: "Branch Validation Summary",
    WorkflowKind.PR: "PR Release Validation Summary",
    WorkflowKind.PUBLISH: "Publish Release Summary",
    WorkflowKind.CREDENTIALS: "PR Release Credentials Validation Summary",
}
OUTPUT_BUDGET = 256 * 1024


def render_summary(data: SummaryData, *, budget=OUTPUT_BUDGET) -> str:
    """Render normalized data, reserving the core document before adding detail."""
    kind = data.context.kind
    parts = [heading(1, TITLES[kind], workflow_information(data))]
    overview = results(data.overview)
    if kind is WorkflowKind.CREDENTIALS and data.credentials:
        overview = table(("Validation", "Result"), (("Credentials Validation", result(data.credentials.result)),))
    sections = [("Validation Overview", overview, None)]
    if kind is WorkflowKind.CREDENTIALS:
        sections.append(("Credentials Validation", data.credentials, credentials.credentials_section))
    else:
        sections.append(("Base Validation", data.base, base.base_section))
        if kind in (WorkflowKind.PR, WorkflowKind.PUBLISH):
            sections.append(("Release Candidate Validation", data.candidate, candidate.candidate_section))
        if kind is WorkflowKind.PUBLISH:
            sections.append(("Release Publication", data.publication, publication.publication_section))
        sections.append(("Test Statistics", data.base, statistics.statistics_section))
    sections.append(("Execution Duration", data.duration, duration.duration_section))
    if kind is not WorkflowKind.CREDENTIALS:
        sections.append(("Runner Environment", data.base, environment.environment_section))
    if data.diagnostics:
        sections.append(("Diagnostics", data.diagnostics, diagnostics.diagnostics_section))
    for index, (title, model, section) in enumerate(sections, 1):
        parts.append(f"## {index}. {title}")
        parts.extend(section(data, index) if section and model is not None else [model or UNAVAILABLE])

    rendered = [part.render(omitted=True) if isinstance(part, Detail) else part for part in parts]
    def size(value):
        return len(value.encode("utf-8"))

    remaining = budget - size(join(*rendered) + "\n")
    if remaining < 0:
        raise ValueError("Summary budget cannot fit required sections")
    for index, part in enumerate(parts):
        if isinstance(part, Detail):
            detailed = part.render()
            additional = size(detailed) - size(rendered[index])
            if additional <= remaining:
                rendered[index] = detailed
                remaining -= additional
    return join(*rendered) + "\n"
