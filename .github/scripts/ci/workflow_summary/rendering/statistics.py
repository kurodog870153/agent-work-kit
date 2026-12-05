from .markdown import PLATFORMS, display, heading, join, number, table


def statistics_section(data, index):
    def counts(field, last_label):
        sources = [getattr(platform.statistics, field) for platform in data.base.platforms]
        return table(("Outcome", *PLATFORMS),
                     ((label, *(display(item, lambda counts: number(getattr(counts, key))) for item in sources))
                      for label, key in (("Total", "total"), ("Passed", "passed"), ("Failed", "failed"),
                                         (last_label, "skipped"))), numeric=(1, 2))

    return [heading(3, f"{index}.1 Rust Tests", join(
        heading(4, "Workspace Tests", counts("workspace", "Skipped")),
        heading(4, "Doc Tests", counts("doc", "Ignored")),
    ))]
