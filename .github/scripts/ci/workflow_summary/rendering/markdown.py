import math
import re
from dataclasses import dataclass
from datetime import timezone
from enum import Enum
from urllib.parse import quote

from ..models.provenance import Availability
from ..models.summary import ValidationStatus


UNAVAILABLE = "Unavailable"
PLATFORMS = ("macOS", "Windows")
HOSTS = ("macOS Codex", "macOS Claude", "Windows Codex", "Windows Claude")
ABNORMAL = {ValidationStatus.FAILED, ValidationStatus.CANCELLED,
            ValidationStatus.TIMED_OUT, ValidationStatus.UNAVAILABLE}
RECOVERY_SKIP = "No separate Home volume available."
SENSITIVE = re.compile(
    r"(?i)gh[pousr]_[a-z0-9_]+|github_pat_[a-z0-9_]+|"
    r"\bbearer\s+\S+|"
    r"(?:authorization|(?:access[_ -]?|admin[_ -]?|gh[_ -]?|release[_ -]?)token|"
    r"password|secret|api[_ -]?key)\s*[:=]\s*\S+|"
    r"-----BEGIN [A-Z ]*PRIVATE KEY-----|[a-z][a-z0-9+.-]*://[^/\s]+@"
)
MARKUP = re.compile(r"[&<>\x22'\\\x60*_\[\]()|~!#@:]")
REPOSITORY = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*/[A-Za-z0-9_-][A-Za-z0-9_.-]*")
SHA = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-f]{64}")
TAG = re.compile(r"v[0-9]+(?:[A-Za-z0-9.+-]*[A-Za-z0-9])?")


def clean(value):
    if not isinstance(value, str) or not value or len(value) > 512 or SENSITIVE.search(value):
        return None
    if any(ord(character) < 32 or ord(character) == 127 or character in "\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069"
           for character in value):
        return None
    return value


def literal(value):
    value = clean(value)
    if value is None:
        return UNAVAILABLE
    escaped = MARKUP.sub(lambda match: f"&#{ord(match[0])};", value)
    return re.sub(r"(?i)\bwww\.", "www&#46;", escaped)


def status(value):
    if isinstance(value, Enum):
        return {"not_applicable": "N/A", "timed_out": "Timed out"}.get(
            value.value, value.value.replace("_", " ").title())
    return UNAVAILABLE


def number(value):
    return str(value) if type(value) is int and value >= 0 else UNAVAILABLE


def display(data, formatter=literal):
    return formatter(data.value) if data.availability is Availability.AVAILABLE else status(data.availability)


def result(row):
    return status(row.status) + (f" — {RECOVERY_SKIP}" if row.reason == RECOVERY_SKIP else "")


def results(rows):
    return table(("Validation", "Result"), ((literal(row.name), result(row)) for row in rows))


def table(headers, rows, *, numeric=()):
    def line(cells):
        return "| " + " | ".join(cells) + " |"

    return "\n".join((line(headers), line("---:" if i in numeric else "---" for i in range(len(headers))),
                      *(line(row) for row in rows)))


def heading(level, title, body):
    return f"{'#' * level} {title}\n\n{body}"


def join(*blocks):
    return "\n\n".join(block for block in blocks if block)


def matrix(columns, headers=PLATFORMS, *, format_row=result, numeric=(), label="Validation", names=None):
    groups = tuple(zip(*columns))
    names = names if names is not None else tuple(group[0].name for group in groups)
    return table((label, *headers),
                 ((literal(name), *(format_row(row) for row in group)) for name, group in zip(names, groups)),
                 numeric=numeric)


def web_root(repository):
    if isinstance(repository, str) and REPOSITORY.fullmatch(repository):
        return f"https://github.com/{repository}"
    return None


def link(label, url):
    return f"[{label}]({url})" if url else label


def commit(repository, sha):
    root = web_root(repository)
    return link(sha, f"{root}/commit/{sha}" if root else None) if isinstance(sha, str) and SHA.fullmatch(sha) else UNAVAILABLE


def run(repository, run_id):
    root = web_root(repository)
    return f"{root}/actions/runs/{run_id}" if root and number(run_id) != UNAVAILABLE and run_id else None


def source_link(context, source=None, *, job=True):
    url = run(context.repository, context.run_id)
    if (source is not None and source.repository == context.repository and source.run_id == context.run_id
            and source.commit == context.commit and 0 < source.attempt <= context.attempt):
        if url and job and number(source.job_id) != UNAVAILABLE and source.job_id:
            return link("Job log", f"{url}/job/{source.job_id}")
    return link(f"Run {number(context.run_id)}", url)


def attempt(context, source):
    if (source is None or source.repository != context.repository or source.run_id != context.run_id
            or source.commit != context.commit or not 0 < source.attempt <= context.attempt):
        return UNAVAILABLE
    suffix = " (Reused)" if source.attempt < context.attempt else ""
    return number(source.attempt) + suffix + (" (Observed)" if source.observed_only else "")


def artifact_rows(context, sources):
    records = {(item.artifact, item.attempt): item for item in sources if item and item.artifact
               and attempt(context, item) != UNAVAILABLE}
    return [(literal(item.artifact), attempt(context, item), source_link(context, item, job=False))
            for item in records.values()]


def metadata_link(context, tag, path):
    root = web_root(context.repository)
    sha = context.commit
    if not tag or not TAG.fullmatch(tag) or path != f".github/release-metadata/{tag}.md":
        return UNAVAILABLE
    return link(literal(f"{tag}.md"), f"{root}/blob/{sha}/{quote(path)}" if root and SHA.fullmatch(sha) else None)


def release_link(context, tag, verified_url):
    root = web_root(context.repository)
    if root and tag and TAG.fullmatch(tag):
        target = f"{root}/releases/tag/{quote(tag)}"
        if verified_url == f"{root}/releases/tag/{tag}":
            return link(literal(tag), target)
    return UNAVAILABLE


def digest(value):
    return f"\x60{value}\x60" if isinstance(value, str) and DIGEST.fullmatch(value) else UNAVAILABLE


def time(value):
    return value.astimezone(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z") if value else UNAVAILABLE


def duration(measurement):
    seconds = measurement.seconds
    if not math.isfinite(seconds) or seconds < 0:
        return UNAVAILABLE
    if 0 < seconds < 0.1 and not measurement.approximate:
        return "<0.1s"
    whole, fraction = divmod(seconds, 1)
    minutes, remainder = divmod(int(whole) * 10 + round(fraction * 10), 600)
    text = f"{remainder / 10:.1f}".removesuffix(".0") + "s"
    return ("~" if measurement.approximate else "") + (f"{minutes}m " if minutes else "") + text


def timed(context, data, maximum=0):
    value = display(data, duration)
    if data.value is not None and maximum and value != UNAVAILABLE:
        blocks = min(20, round(20 * (data.value.seconds / maximum)))
        if blocks:
            value = "█" * blocks + " " + value
    producer = attempt(context, data.source)
    return f"{value} — Attempt {producer}" if data.value is not None and ("(Reused)" in producer or "(Observed)" in producer) else value


def scope(label, items):
    return f"{label}: " + "; ".join(literal(item) for item in items) if items else f"{label}: {UNAVAILABLE}"


@dataclass(frozen=True)
class Detail:
    title: str
    content: str
    count: int
    source: str
    opened: bool = False

    def render(self, *, omitted=False):
        summary = f"<details{' open' if self.opened else ''}>\n<summary>{self.title}</summary>"
        content = (f"{self.count} records omitted of {self.count}. {self.source}"
                   if omitted else self.content)
        return join(summary, content, "</details>")
