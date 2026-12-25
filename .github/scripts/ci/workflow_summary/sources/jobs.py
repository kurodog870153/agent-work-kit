from dataclasses import replace
import subprocess

from ..models.context import WorkflowKind
from ..models.provenance import Availability, DataValue, EvidenceSource
from .records import decode_json


def _copied_execution(job):
    created, started, completed = (job.get(key) for key in ("created_at", "started_at", "completed_at"))
    # GitHub timestamps in Jobs API snapshots are UTC ISO 8601.
    return (all(isinstance(value, str) and value.endswith("Z") for value in (created, started, completed))
            and started <= completed < created and job.get("status") == "completed"
            and isinstance(job.get("steps"), list) and bool(job["steps"]))


def _same_execution(current, previous):
    return all(current.get(field) == previous.get(field)
               for field in ("started_at", "completed_at", "status", "conclusion", "steps"))


def collect_jobs(context):
    endpoint = f"repos/{context.repository}/actions/runs/{context.run_id}"
    job_shas = {context.commit}
    if context.pr_head_sha:
        job_shas.add(context.pr_head_sha)
    invalid_snapshot = False

    def read(suffix, attempt=None):
        nonlocal invalid_snapshot
        for _ in range(2):
            try:
                response = subprocess.run(
                    ["gh", "api", "--paginate", "--slurp", endpoint + suffix],
                    capture_output=True, check=True, timeout=45,
                )
                pages = decode_json(response.stdout)
                if not isinstance(pages, list) or not pages or any(not isinstance(page.get("jobs"), list) for page in pages):
                    raise ValueError("Invalid jobs response")
                jobs = [job for page in pages for job in page["jobs"]]
                ids = set()
                names = set()
                for job in jobs:
                    job_id = job["id"]
                    name = job["name"]
                    if (type(job_id) is not int or job_id <= 0 or job_id in ids
                            or not isinstance(name, str) or not name or name in names
                            or type(job.get("run_id")) is not int or job["run_id"] != context.run_id
                            or job.get("head_sha") not in job_shas):
                        raise ValueError("Invalid job identity")
                    reported = job.get("run_attempt")
                    if reported is not None and (
                        type(reported) is not int or not 1 <= reported <= context.attempt
                        or (attempt is not None and reported != attempt)
                    ):
                        raise ValueError("Invalid job attempt")
                    ids.add(job_id)
                    names.add(name)
                return jobs
            except (AttributeError, ValueError, KeyError, TypeError):
                # Conflicting or incomplete provenance must not fall back to
                # an older successful snapshot of this run.
                invalid_snapshot = True
                return None
            except (OSError, subprocess.SubprocessError):
                continue
        return None

    latest = read("/jobs?filter=latest&per_page=100")
    if invalid_snapshot:
        return {}
    jobs = {} if latest is None else {job["name"]: job for job in latest}
    unresolved = set(jobs)
    matched_attempts = {}
    for attempt in range(context.attempt, 0, -1):
        if latest is not None and not unresolved:
            break
        records = read(f"/attempts/{attempt}/jobs?per_page=100", attempt)
        if invalid_snapshot:
            return {}
        if records is None:
            break
        for job in records:
            name = job["name"]
            if latest is None:
                selected = jobs.get(name)
                if selected is None:
                    jobs[name] = {**job, "run_attempt": None if _copied_execution(job) else attempt}
                elif (selected["run_attempt"] is None and _same_execution(selected, job)
                      and not _copied_execution(job)):
                    jobs[name] = {**job, "run_attempt": attempt}
            elif name in unresolved:
                selected = jobs[name]
                if _copied_execution(selected):
                    if _same_execution(selected, job) and not _copied_execution(job):
                        jobs[name] = {**job, "run_attempt": attempt}
                        unresolved.remove(name)
                elif selected["id"] == job["id"] and selected.get("run_attempt", attempt) == attempt:
                    # Partial reruns can list the same job ID in multiple
                    # snapshots. Keep walking back to its original attempt.
                    matched_attempts[name] = attempt
                    if attempt == 1 or job.get("run_attempt") is not None or selected.get("run_attempt") is not None:
                        jobs[name] = {**selected, "run_attempt": attempt}
                        unresolved.remove(name)
                elif selected["id"] != job["id"] and name in matched_attempts:
                    jobs[name] = {**selected, "run_attempt": matched_attempts[name]}
                    unresolved.remove(name)
                else:
                    del jobs[name]
                    unresolved.remove(name)
        if latest is not None:
            for name in unresolved - {job["name"] for job in records}:
                if name in matched_attempts:
                    jobs[name] = {**jobs[name], "run_attempt": matched_attempts[name]}
                    unresolved.remove(name)
    if latest is not None:
        for name in unresolved:
            jobs[name] = {**jobs[name], "run_attempt": None}

    return jobs


def find_step(job, name):
    steps = (job or {}).get("steps")
    if not isinstance(steps, (list, tuple)):
        return None
    matches = [step for step in steps if isinstance(step, dict) and step.get("name") == name]
    return matches[0] if len(matches) == 1 else None


def producer_source(context, job, consumed_attempt=None, *, platform=None):
    observed_id = (job or {}).get("id")
    if type(observed_id) is not int or observed_id < 1:
        observed_id = None
    if consumed_attempt is None and observed_id is None:
        return DataValue(Availability.UNAVAILABLE)
    attempt = consumed_attempt if consumed_attempt is not None else (job or {}).get("run_attempt")
    if type(attempt) is str and attempt.isascii() and attempt.isdecimal():
        attempt = int(attempt)
    if type(attempt) is not int or not 1 <= attempt <= context.attempt:
        return DataValue(Availability.UNAVAILABLE)
    job_id = observed_id if job and job.get("run_attempt") == attempt else None
    return DataValue(Availability.AVAILABLE, EvidenceSource(
        context.repository, context.run_id, context.commit, attempt, job_id, platform=platform,
    ))


def validation_terminal(context, needs):
    terminal = {
        WorkflowKind.BRANCH: "base-validation",
        WorkflowKind.PR: "candidate-validation",
        WorkflowKind.PUBLISH: "verify-published-release",
    }.get(context.kind)
    stage = needs.get(terminal) if terminal else None
    return stage if isinstance(stage, dict) else {}


def _forwarded_attempt(stage, platform, cli):
    role = {"macos-arm64": "macos", "windows-x64-msvc": "windows"}.get(platform)
    outputs = stage.get("outputs")
    key = f"{role}-{'cli' if cli else 'package'}-attempt"
    return outputs.get(key) if role and isinstance(outputs, dict) else None


def validation_producer(context, needs, job, platform, *, cli):
    # Only the terminal's forwarded producer outputs establish consumption.
    # Missing outputs must never fall back to the latest producer job.
    attempt = _forwarded_attempt(validation_terminal(context, needs), platform, cli)
    if attempt in (None, ""):
        return DataValue(Availability.UNAVAILABLE)
    return producer_source(context, job, attempt, platform=platform)


def observed_artifact_producer(context, needs, job, platform, upload, *, cli):
    """Only recover an upload confirmed by the resolved Job when no consumer is proven."""
    stage = validation_terminal(context, needs)
    if stage.get("result") not in ("failure", "cancelled", "skipped", "timed_out"):
        return None
    if _forwarded_attempt(stage, platform, cli) not in (None, ""):
        # Invalid or supplied consumer identity may not be replaced.
        return None
    step = find_step(job, upload)
    if not step or step.get("outcome", step.get("conclusion")) != "success":
        return None
    source = producer_source(context, job, platform=platform).value
    return replace(source, observed_only=True) if source is not None else None
