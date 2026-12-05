from .markdown import commit, heading, join, literal, metadata_link, result, scope, status, table


def candidate_section(data, index):
    item = data.candidate
    context = data.context
    return [join(
        f"**Confirm Candidate Validation: {result(item.result)}**",
        heading(3, f"{index}.1 Version Information", join(
            f"Version Baseline Commit: {commit(context.repository, item.baseline_commit)}",
            table(("Version", "Baseline", "Candidate", "Change"),
                  ((name, literal(version.baseline), literal(version.candidate), status(version.change))
                   for name, version in (("Project", item.project), ("Rust Workspace", item.rust)))),
        )),
        heading(3, f"{index}.2 Release Metadata", table(("Field", "Value"), (
            ("Candidate Tag", literal(item.tag)), ("Metadata", metadata_link(context, item.tag, item.metadata_path)),
            ("Release Title", literal(item.title)),
        ))),
        heading(3, f"{index}.3 Validation Results", join(
            table(("Validation", "Result"), (("Candidate Version, Availability and Metadata", result(item.validation)),)),
            scope("Validation Scope", item.scope),
        )),
    )]
