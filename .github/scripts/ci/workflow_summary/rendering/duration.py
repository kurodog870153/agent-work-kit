from ..models.context import WorkflowKind
from ..models.provenance import Availability
from .base import hosts
from .markdown import (ABNORMAL, HOSTS, PLATFORMS, Detail, heading, join, literal, matrix, source_link,
                       table, time, timed)


def duration_section(data, index):
    context = data.context
    credentials = context.kind is WorkflowKind.CREDENTIALS
    duration = data.duration
    title = "Credentials Elapsed at Summary" if credentials else "Workflow Elapsed"
    elapsed = heading(3, f"{index}.1 {title}", join(table(("Field", "Value"), (
        ("Credentials Started At" if credentials else "Started At", time(duration.started)),
        ("Summary Generated At", time(duration.generated)),
        ("Credentials Elapsed at Summary" if credentials else "Elapsed at Summary", timed(context, duration.elapsed)),
    )), "Elapsed covers credential checking and summary preparation." if credentials else
        "Elapsed covers the current attempt up to summary generation."))

    def shared(rows):
        return heading(3, f"{index}.2 Shared Job Duration", table(("Job", "Duration"),
                       ((literal(name), timed(context, row.duration)) for name, row in rows), numeric=(1,)))

    if credentials:
        return [join(elapsed, shared((("Validate Release Credentials", data.credentials.result),)))]

    labels = ("Preflight", "Strict Evidence Gate", "Confirm Base Validation")
    rows = list(zip(labels, data.base.jobs))
    if data.candidate:
        rows.extend((("Candidate Validation", data.candidate.job), ("Confirm Candidate Validation", data.candidate.result)))
    if data.publication:
        rows.extend((row.name, row) for row in data.publication.jobs)
    platforms = data.base.platforms

    def bars(columns, labels=PLATFORMS, *, label="Phase", names=None):
        maximum = max((row.duration.value.seconds for column in columns for row in column
                       if row.duration.value is not None), default=0)
        return matrix(columns, labels, format_row=lambda row: timed(context, row.duration, maximum),
                      label=label, names=names)

    jobs = tuple(platform.jobs for platform in platforms)
    job_table = bars(jobs, label="Job", names=("CLI Validation", "Package Validation", "Package Checksum Verification"))
    comparisons = (
        ("CLI Phase Duration", tuple(platform.cli for platform in platforms), PLATFORMS),
        ("Package and Installer Phase Duration",
         tuple((*platform.package, *(row for row in platform.installer
                                    if row.name in ("Installer Core", "Cross-volume Recovery", "Installer E2E")),
                platform.checksum) for platform in platforms), PLATFORMS),
        ("Platform-specific Installer Phase Duration",
         (tuple(row for platform in platforms for row in platform.installer
                if row.name not in ("Installer Core", "Cross-volume Recovery", "Installer E2E")),), ("Duration",)),
        ("Host Phase Duration", hosts(platforms, ("Package Build", "Package Integrity", "Downloader E2E",
                                                  "Installed Host Smoke")), HOSTS),
    )
    detail = Detail("Detailed Phase Duration",
                    join(*(heading(4, title, bars(columns, labels)) for title, columns, labels in comparisons)),
                    sum(len(columns[0]) for _, columns, _ in comparisons), source_link(context),
                    any(row.status in ABNORMAL or row.duration.availability is Availability.UNAVAILABLE
                        for _, columns, _ in comparisons for column in columns for row in column))
    notes = ("~ indicates approximate durations from GitHub timestamps. Current-attempt elapsed excludes reused durations. "
             "Installer E2E includes Installed Host Smoke. Each comparison block uses its own common scale.")
    return [join(elapsed, shared(rows), heading(3, f"{index}.3 Platform Job Duration", job_table), notes), detail]
