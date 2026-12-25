"""Collect the repository Summary inputs without running formal validators."""
from dataclasses import replace
import json
import re

from ..models.context import WorkflowKind
from . import validation
from .api import release_state, run_attempt
from .artifacts import Artifacts, package_checksums
from .jobs import collect_jobs, find_step, observed_artifact_producer, producer_source, validation_producer, validation_terminal
from .publication import observed_release_verification, release_content, signed_checksums
from .records import Record
from .repository import read_commit_text, read_workspace_manifest

from package_validation_results import PACKAGE_HOST_PHASES, PACKAGE_SHARED_PHASES, platform_installer_phases

BASE_JOBS = {
    "validation": ("preflight", "strict-validation-evidence", "confirm-base-validation"),
    "cli-validation": ("validate-and-build-cli-macos", "validate-and-build-cli-windows"),
    "build-and-validate-packages": (
        "build-and-verify-macos-package", "build-and-verify-windows-package",
        "verify-macos-release-package-checksums", "verify-windows-release-package-checksums",
    ),
}
CANDIDATE_JOBS = ("validate-candidate", "confirm-candidate-validation")
PUBLISH_JOBS = (
    "prepare-release-content", "create-release-tag", "validate-release-publication",
    "verify-and-attest-release-assets", "prepare-and-publish-release", "verify-published-release",
)


def _observed_jobs(context):
    records = collect_jobs(context)
    workflows = dict(BASE_JOBS)
    if context.kind in (WorkflowKind.PR, WorkflowKind.PUBLISH):
        workflows["release-candidate-validation"] = CANDIDATE_JOBS
    if context.kind is WorkflowKind.PUBLISH:
        workflows["publish-release"] = PUBLISH_JOBS
    selected = {}
    if not records:
        return selected
    for filename, roles in workflows.items():
        workflow = read_commit_text(context, f".github/workflows/{filename}.yml").data
        if not isinstance(workflow, str):
            continue
        for role in roles:
            match = re.search(rf"^  {role}:\s*\n    name: ([^\r\n]+)", workflow, re.MULTILINE)
            if match:
                name = match[1]
                results = [job for label, job in records.items() if label.split(" / ")[-1] == name]
                if len(results) == 1:
                    selected[role] = results[0]
    return selected


def _versions(context):
    raw = read_commit_text(context, "VERSION").data
    version = raw.strip() if isinstance(raw, str) else None
    if not version or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?(?:\+[A-Za-z0-9.-]+)?", version):
        version = None
    files, issues = {}, {}
    if context.kind is WorkflowKind.BRANCH:
        return files, version, issues
    files["candidate", "VERSION"] = raw
    files["baseline", "VERSION"] = read_commit_text(context, "VERSION", baseline=True).data
    for side in ("baseline", "candidate"):
        manifest = read_workspace_manifest(context, baseline=side == "baseline")
        files[side, "workspace-manifest"] = manifest.data
        if manifest.issue:
            issues[f"{side}-workspace-manifest"] = manifest.issue
    if version is not None:
        path = f".github/release-metadata/v{version}.md"
        files["candidate", path] = read_commit_text(context, path).data
    return files, version, issues


def _platform_evidence(artifacts, needs, jobs, platform, version, store):
    context = artifacts.context
    role = platform.split("-", 1)[0]
    cli_job = jobs.get(f"validate-and-build-cli-{role}")
    package_job = jobs.get(f"build-and-verify-{role}-package")
    rust = validation_producer(context, needs, cli_job, platform, cli=True).value
    package = validation_producer(context, needs, package_job, platform, cli=False).value
    unresolved = Record(issue="Unresolved Producer Attempt")

    def save(key, record):
        store((platform, key), record)

    os_name = "macOS" if role == "macos" else "Windows"

    def selected(producer, job, upload, *, is_cli_producer, performed=None):
        if producer is not None:
            return producer
        actual = find_step(job, performed) if performed else None
        if actual and actual.get("outcome", actual.get("conclusion")) == "skipped":
            return None
        return observed_artifact_producer(context, needs, job, platform, upload, cli=is_cli_producer)

    rust_report = selected(rust, cli_job, "Upload Rust test evidence", is_cli_producer=True)
    binary_producer = selected(rust, cli_job, "Upload validated release binaries", is_cli_producer=True)
    simulation_producer = selected(rust, cli_job, "Upload Host simulation evidence", is_cli_producer=True,
                                   performed="Simulate Host behaviour with the release binaries")
    phase_producer = selected(package, package_job, f"Upload {os_name} package validation results", is_cli_producer=False)
    zip_producer = selected(package, package_job, f"Upload {os_name} release ZIPs", is_cli_producer=False)
    checksum_producer = selected(package, package_job, f"Upload {os_name} ZIP checksums", is_cli_producer=False)
    installed_producer = selected(package, package_job, f"Upload {os_name} Host simulation evidence", is_cli_producer=False,
                                  performed=f"Verify {os_name} release installation")

    identity = validation.binary_identity(artifacts, binary_producer) if binary_producer else unresolved
    save("binary-identity", identity)
    save("binary-simulation", validation.binary_simulation(artifacts, simulation_producer, identity)
         if simulation_producer or identity.data is not None else unresolved)
    save("rust-tests", validation.rust_tests(artifacts, rust_report) if rust_report else unresolved)
    for phase in (*PACKAGE_SHARED_PHASES, *platform_installer_phases(platform)):
        save(phase, validation.package_phase(artifacts, phase_producer, phase) if phase_producer else unresolved)
    save("package-checksums", package_checksums(
        artifacts, checksum_producer,
        {validation.package_filename(version, host, platform) for host in ("codex", "claude")},
    ) if checksum_producer and version else unresolved)
    for host in ("codex", "claude"):
        for phase in PACKAGE_HOST_PHASES:
            key = f"{phase}-{host}"
            save(key, validation.package_phase(artifacts, phase_producer, key) if phase_producer else unresolved)
        package_host = replace(zip_producer, host=host) if zip_producer else None
        save(f"package-metadata-{host}", validation.package_metadata(artifacts, package_host, version)
             if package_host else unresolved)
        installed_host = replace(installed_producer, host=host) if installed_producer else None
        # A credible failed or partial smoke record remains observable even
        # when the original binary was not consumed by the terminal Gate.
        save(f"installed-host-{host}", validation.installed_host(artifacts, installed_host, binary_producer, identity, version)
             if installed_host else unresolved)


def _publication_evidence(artifacts, needs, jobs, version, store):
    if not version:
        return ()
    from release_publication_checks import expected_assets

    context = artifacts.context
    tag = f"v{version}"
    expected = expected_assets(version)
    terminal = needs.get("verify-published-release")
    outputs = terminal.get("outputs") if isinstance(terminal, dict) else None
    outputs = outputs if isinstance(outputs, dict) else {}
    job = jobs.get("prepare-release-content")
    # Prefer the consumed release-content attempt. Before any content is
    # consumed, a confirmed upload is still valid observed producer evidence.
    # Never replace a supplied invalid attempt.
    content = Record(issue="Unresolved Producer Attempt")
    content_attempt = outputs.get("release-content-artifact-attempt")
    if content_attempt not in (None, ""):
        if outputs.get("tag") == tag and outputs.get("version") == version:
            content = release_content(artifacts, job, outputs)
        else:
            content = Record(issue="Identity Mismatch")
    elif (not outputs.get("artifact-attempt") and isinstance(terminal, dict)
          and terminal.get("result") in ("failure", "cancelled", "skipped", "timed_out")):
        uploaded = find_step(job, "Upload validated release content")
        producer = producer_source(context, job).value
        if producer and uploaded and uploaded.get("outcome", uploaded.get("conclusion")) == "success":
            content = release_content(artifacts, job, {
                "version": version, "tag": tag, "release-content-artifact-attempt": producer.attempt,
            })
            if content.source:
                content = replace(content, source=replace(content.source, observed_only=True))
    store("release-content", content)
    signed = signed_checksums(artifacts, jobs.get("verify-and-attest-release-assets"), outputs, version, expected)
    store("signed-assets", signed)
    verification = observed_release_verification(artifacts, needs, jobs.get("verify-published-release"),
                                                 version, signed=signed)
    store("release-verification", verification)
    # The candidate is pinned to the checkout VERSION even when publication
    # stopped before creating any artifact. Always distinguish absence from
    # a failed or ambiguous API observation.
    store("release-state", release_state(context, tag))
    return expected


def collect_summary(context, needs):
    jobs = _observed_jobs(context)
    job_sources = {role: source for role, job in jobs.items()
                   if (source := producer_source(context, job).value) is not None}
    version_files, version, issues = _versions(context)
    lean_toolchain = read_commit_text(context, "formal-verification/lean-toolchain").data
    lean_match = re.fullmatch(r"leanprover/lean4:(v[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?)",
                              lean_toolchain.strip()) if isinstance(lean_toolchain, str) else None
    evidence, evidence_sources = {}, {}

    def store(key, record):
        if record.data is not None:
            evidence[key] = record.data
        if record.source is not None:
            evidence_sources[key] = record.source
        if record.issue:
            issues[key] = record.issue

    outputs = validation_terminal(context, needs).get("outputs")
    output = outputs.get("preflight-python") if isinstance(outputs, dict) else None
    source = job_sources.get("preflight")
    if output and source:
        try:
            runtime = json.loads(output)
        except (ValueError, TypeError):
            runtime = None
        if (isinstance(runtime, dict) and runtime.get("commit") == context.commit
                and runtime.get("run_id") == str(context.run_id)
                and runtime.get("run_attempt") == str(source.attempt)):
            store("preflight-python", Record(data=runtime.get("python_version"), source=source))
        else:
            store("preflight-python", Record(issue="Identity Mismatch", source=source))

    expected = ()
    with Artifacts(context) as artifacts:
        for platform in validation.PACKAGE_TARGETS:
            _platform_evidence(artifacts, needs, jobs, platform, version, store)
        if context.kind is WorkflowKind.PUBLISH:
            expected = _publication_evidence(artifacts, needs, jobs, version, store)
    return (jobs, job_sources, evidence, evidence_sources), {
        "attempt_record": run_attempt(context), "evidence_issues": issues,
        "version_files": version_files, "expected_assets": expected,
        "lean_version": lean_match[1] if lean_match else None,
    }
