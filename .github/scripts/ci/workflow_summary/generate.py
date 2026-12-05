from datetime import datetime, timezone

from .context import read_context, read_terminal_needs
from .models.context import WorkflowKind
from .normalization.summary import normalize_summary
from .rendering.document import render_summary


def generate(kind, environ):
    context = read_context(kind, environ)
    needs = read_terminal_needs(context, environ)
    inputs = ({}, {}, {}, {})
    options = {}
    if kind is not WorkflowKind.CREDENTIALS:
        from .sources.summary import collect_summary

        inputs, options = collect_summary(context, needs)
    data = normalize_summary(context, datetime.now(timezone.utc), needs, *inputs, **options)
    markdown = render_summary(data)
    with context.summary_path.open("a", encoding="utf-8", newline="\n") as summary:
        summary.write(markdown)
