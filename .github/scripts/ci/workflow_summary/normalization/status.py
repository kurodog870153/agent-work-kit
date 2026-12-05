from dataclasses import replace
from datetime import datetime, timezone
import math

from ..models.provenance import Availability, DataValue
from ..models.summary import ValidationStatus as Status
from ..models.validation import ExecutionDuration, Measurement, Validation

OUTCOMES = {
    "success": Status.PASSED, "passed": Status.PASSED,
    "failure": Status.FAILED, "failed": Status.FAILED,
    "cancelled": Status.CANCELLED, "skipped": Status.SKIPPED,
    "timed_out": Status.TIMED_OUT,
}


def outcome(raw):
    return OUTCOMES.get(raw, Status.UNAVAILABLE) if isinstance(raw, str) else Status.UNAVAILABLE


def value(raw, source=None, *, missing=Availability.UNAVAILABLE):
    return DataValue(Availability.AVAILABLE, raw, source) if raw is not None else DataValue(missing, source=source)


def measurement(seconds, source=None, *, approximate=False, missing=Availability.UNAVAILABLE):
    if type(seconds) in (int, float) and 0 <= seconds < math.inf:
        return value(Measurement(seconds, approximate), source)
    return value(None, source, missing=missing)


def timestamp(raw):
    if not isinstance(raw, str):
        return None
    try:
        parsed = datetime.fromisoformat(raw)
        return parsed.astimezone(timezone.utc) if parsed.utcoffset() is not None else None
    except (ValueError, OverflowError):
        return None


def elapsed(context, generated, attempt_record):
    started = None
    if context.credentials_started is not None and context.kind.value == "credentials":
        try:
            started = datetime.fromtimestamp(context.credentials_started, timezone.utc)
        except (ValueError, OSError, OverflowError):
            pass
    elif attempt_record.get("id") == context.run_id and attempt_record.get("run_attempt") == context.attempt:
        started = timestamp(attempt_record.get("run_started_at"))
    if started and started <= generated:
        return ExecutionDuration(started, generated, measurement(
            (generated - started).total_seconds(), approximate=context.kind.value != "credentials",
        ))
    return ExecutionDuration(None, generated, measurement(None))


def validation(name, state, *, source=None, duration=None, issue=None, reason=None, platform=None, host=None):
    if duration is None:
        missing = {
            Status.SKIPPED: Availability.NOT_EXECUTED,
            Status.NOT_APPLICABLE: Availability.NOT_APPLICABLE,
        }.get(state, Availability.UNAVAILABLE)
        duration = measurement(None, source, missing=missing)
    return Validation(name, state, duration, source, reason, issue, platform, host)


def job_result(name, job, source=None):
    if job is None:
        return validation(name, Status.UNAVAILABLE, source=source, issue="Missing Job Record")
    state = outcome(job.get("conclusion"))
    if source is None and "run_attempt" in job:
        return validation(name, state, issue="Unresolved Producer Attempt")
    return validation(name, state, source=source, duration=timing(job, state, source),
                      issue="Invalid Evidence" if state is Status.UNAVAILABLE else None)


def timing(raw, state, source):
    start, end = timestamp(raw.get("started_at")), timestamp(raw.get("completed_at"))
    if start and end and state is not Status.SKIPPED:
        return measurement((end - start).total_seconds(), source, approximate=True)
    return None


def step_result(name, job, step_name, source=None, *, require_outcome=False):
    if job is None:
        return validation(name, Status.UNAVAILABLE, source=source, issue="Missing Job Record")
    steps = job.get("steps")
    if not isinstance(steps, (list, tuple)):
        steps = ()
    matches = [step for step in steps if isinstance(step, dict) and step.get("name") == step_name]
    if not matches and outcome(job.get("conclusion")) is Status.SKIPPED:
        return validation(name, Status.SKIPPED, source=source,
                          issue="Unresolved Producer Attempt" if source is None and "run_attempt" in job else None)
    if len(matches) != 1:
        if source is None and "run_attempt" in job:
            return validation(name, Status.UNAVAILABLE, issue="Unresolved Producer Attempt")
        return validation(name, Status.UNAVAILABLE, source=source,
                          issue="Duplicate Evidence" if matches else "Missing Step Record")
    raw = matches[0]
    observed = raw.get("outcome", raw.get("conclusion"))
    if require_outcome and "outcome" not in raw and observed == "success":
        observed = None
    state = outcome(observed)
    if source is None and "run_attempt" in job:
        return validation(name, Status.UNAVAILABLE if state is Status.PASSED else state,
                          issue="Unresolved Producer Attempt")
    return validation(name, state, source=source, duration=timing(raw, state, source),
                      issue="Missing Required Field" if state is Status.UNAVAILABLE else None)


def with_evidence(step, record, *, required=True):
    if step.issue == "Unresolved Producer Attempt":
        return step
    if record.status is Status.UNAVAILABLE:
        if step.status is Status.SKIPPED and record.issue in ("Missing Evidence File", "Unresolved Producer Attempt"):
            return step
        if step.status in (Status.CANCELLED, Status.TIMED_OUT, Status.FAILED):
            return step if record.issue == "Missing Evidence File" else replace(step, issue=record.issue)
        return record if required or step.status is Status.UNAVAILABLE else step
    # A newer observed failure or unknown step cannot be masked by a reused
    # successful record. The consumed provenance is still retained separately.
    if (step.source and record.source and step.source.attempt > record.source.attempt
            and step.status in (Status.FAILED, Status.CANCELLED, Status.TIMED_OUT, Status.SKIPPED, Status.UNAVAILABLE)):
        return step
    if step.status not in (Status.UNAVAILABLE, record.status):
        chosen = step if step.status in (Status.FAILED, Status.CANCELLED, Status.TIMED_OUT, Status.SKIPPED) else record
        return replace(chosen, issue="Conflicting Evidence")
    return record
