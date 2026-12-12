from dataclasses import replace
import re

from ..models.base import BaseValidation, HostIdentity, PlatformValidation
from ..models.diagnostics import Category, Diagnostic
from ..models.provenance import Availability
from ..models.summary import ComparisonStatus, ValidationStatus as Status
from .diagnostics import evidence_issue
from .rust import binary_hashes, consistency, statistics
from .status import job_result, measurement, outcome, step_result, validation, value, with_evidence

PLATFORMS = (("macos-arm64", "macOS", "macos", "ARM64"), ("windows-x64-msvc", "Windows", "windows", "x64"))
HOSTS = ("codex", "claude")
RECOVERY_SKIP = "No separate Home volume available."
STRICT_SCOPE = ("Rust Workspace and Doc Tests", "Binary Identity and Simulation", "Package and Installer",
                "Installed Host", "ZIP and Checksum")
PREFLIGHT = (
    ("Workflow Syntax", "Check workflow YAML syntax"),
    ("Approved Actions", "Check approved workflow actions"),
    ("Platform-independent Tests", "Test platform-independent scripts"),
    ("Lean Toolchain", "Set up pinned Lean toolchain"),
    ("Lean Proofs and Integrity", "Verify Lean proofs and integrity"),
)
CLI_STEPS = (
    ("Checkout Integrity", "Verify checkout preserves repository line endings", None),
    ("Formatting", "Check Rust formatting", None),
    ("Clippy", "Check Rust lints", None),
    ("Workspace Tests", "Run Rust unit and integration tests", "test"),
    ("Doc Tests", "Run Rust doc tests", "doc"),
    ("Test Results Enforcement", "Enforce Rust test results", None),
    ("Release Binary Build", "Build Work and Skill release binaries", None),
    ("Binary Host Simulation", "Simulate Host behaviour with the release binaries", "binary"),
)
CLI_ENV = ("runner_os", "runner_arch", "runner_image", "toolchain", "rustc", "cargo", "target")
PACKAGE_ENV = ("runner_label", "runner_os", "cpu_architecture", "runner_image_name", "runner_image_version",
               "os_name", "os_version", "os_build")


def _fields(raw, keys):
    return tuple((key, raw[key]) for key in keys if isinstance(raw.get(key), str) and raw[key]) or None


def _row_from_record(name, raw, source, issue=None, *, phase=False):
    if raw is None:
        return validation(name, Status.UNAVAILABLE, source=source, issue=issue or "Missing Evidence File")
    if phase:
        code = raw.get("exit_code")
        state = Status.PASSED if type(code) is int and code == 0 else (
            Status.FAILED if type(code) is int else Status.UNAVAILABLE)
    else:
        state = outcome(raw.get("status"))
        code = raw.get("exit_code")
        if type(code) is int and state in (Status.PASSED, Status.FAILED) and (code == 0) != (state is Status.PASSED):
            return validation(name, Status.FAILED, source=source, issue="Conflicting Evidence",
                              duration=measurement(raw.get("duration_seconds"), source))
    return validation(name, state, source=source, duration=measurement(raw.get("duration_seconds"), source)
                      if raw.get("duration_seconds") is not None else None,
                      issue=issue or ("Invalid Evidence" if state is Status.UNAVAILABLE else None))


def normalize_base(result, jobs, job_sources, evidence, evidence_sources, issues):
    platforms, diagnostics = [], []
    for platform, os_name, role, arch in PLATFORMS:
        def record(key):
            return evidence.get((platform, key))

        def source(key):
            return evidence_sources.get((platform, key))

        def step(label, job_id, actual, **options):
            row = step_result(label, jobs.get(job_id), actual, job_sources.get(job_id), **options)
            return replace(row, platform=platform)

        def observed(label, key, *, phase=False):
            return _row_from_record(label, record(key), source(key), issues.get((platform, key)), phase=phase)

        cli_job = f"validate-and-build-cli-{role}"
        package_job = f"build-and-verify-{role}-package"
        checksum_job = f"verify-{role}-release-package-checksums"
        rust_report = record("rust-tests") or {}
        binary = record("binary-identity") or {}
        hashes = binary_hashes(binary)
        rust = []
        for label, actual, phase in CLI_STEPS:
            row = step(label, cli_job, actual, require_outcome=phase in ("test", "doc"))
            if phase in ("test", "doc"):
                detail = rust_report.get("phases", {}).get(phase) if isinstance(rust_report.get("phases"), dict) else None
                proof = _row_from_record(label, detail, source("rust-tests"), issues.get((platform, "rust-tests")))
                row = with_evidence(row, proof)
            elif phase == "binary":
                proof = observed(label, "binary-simulation")
                if (proof.duration.value is None and row.duration.value is not None
                        and (not proof.source or not row.source or proof.source.attempt == row.source.attempt)):
                    proof = replace(proof, duration=row.duration)
                row = with_evidence(row, proof, required=True)
            rust.append(replace(row, platform=platform))
        package = (
            step("Native Architecture", package_job, f"Require native {arch} runner"),
            step("Native Regression", package_job, f"Verify {os_name} installer prerequisites"),
            step("Batch Line Endings", package_job, "Verify batch line endings") if role == "windows"
            else validation("Batch Line Endings", Status.NOT_APPLICABLE, platform=platform),
            step("Binary Identity", package_job, "Verify validated binary identity"),
        )
        combined = step("Package Execution", package_job, f"Package and verify {os_name} ZIP")
        installed = step("Installer E2E", package_job, f"Verify {os_name} release installation")
        checksum = step("Package Checksum Verification", checksum_job, f"Verify {os_name} package checksums")
        manifest = record("package-checksums") or {}
        manifest_source = source("package-checksums")
        hosts = []
        environments = []
        identities = []
        for host in HOSTS:
            for label, key in (("Package Build", "package-build"), ("Package Integrity", "package-integrity"),
                               ("Downloader E2E", "downloader"), ("Installed Host Smoke", "installed-host")):
                proof = observed(label, f"{key}-{host}", phase=key != "installed-host")
                parent = installed if key == "installed-host" else combined
                # A parent may establish non-execution, but never a child's
                # result or duration on cancellation/failure. Old consumed
                # reports remain traceable, not evidence of a newer step.
                if parent.issue == "Unresolved Producer Attempt" or (
                    parent.source and proof.source and parent.source.attempt > proof.source.attempt
                    and parent.status is not Status.PASSED
                ):
                    proof = validation(label, Status.UNAVAILABLE, source=proof.source,
                                       issue="Unresolved Producer Attempt")
                elif parent.status is Status.SKIPPED:
                    proof = with_evidence(validation(label, Status.SKIPPED, source=parent.source), proof)
                hosts.append(replace(proof, platform=platform, host=host))
            metadata = record(f"package-metadata-{host}") or {}
            environment = metadata.get("tested_environment")
            environments.append(_fields(environment, PACKAGE_ENV) if isinstance(environment, dict) else None)
            smoke = record(f"installed-host-{host}") or {}
            filename = smoke.get("zip")
            digest = smoke.get("zip_sha256")
            binaries = binary_hashes({"sha256": smoke.get("binary_sha256")})
            if not isinstance(filename, str) or not re.fullmatch(r"[A-Za-z0-9_.+-]+\.zip", filename):
                filename = None
            if not isinstance(digest, str) or not re.fullmatch(r"[a-f0-9]{64}", digest):
                digest = None
            smoke_source = source(f"installed-host-{host}")
            chain = ComparisonStatus.UNAVAILABLE
            metadata_source = source(f"package-metadata-{host}")
            identity_source = source("binary-identity")
            # The exact metadata source filename identifies the host ZIP.
            # Compare the installed digest with its original producer's
            # verified manifest, without re-hashing or re-running the Gate.
            expected_name = metadata_source.filename if metadata_source else None
            expected_digest = manifest.get(expected_name) if expected_name else None
            same_package = (metadata and smoke_source and metadata_source and manifest_source
                            and smoke_source.attempt == metadata_source.attempt == manifest_source.attempt)
            if binaries and hashes and binaries != hashes:
                chain = ComparisonStatus.MISMATCH
            elif same_package and filename and digest and expected_name and (
                    filename != expected_name or (expected_digest and digest != expected_digest)):
                chain = ComparisonStatus.MISMATCH
            elif (same_package and identity_source and binaries and binaries == hashes
                  and filename == expected_name and expected_digest and digest == expected_digest
                  and not any(item.observed_only for item in
                              (smoke_source, metadata_source, manifest_source, identity_source))
                  and checksum.status is Status.PASSED and hosts[-1].status is Status.PASSED):
                chain = ComparisonStatus.MATCHED
            elif hosts[-1].status is Status.SKIPPED:
                chain = ComparisonStatus.NOT_EXECUTED
            if chain is ComparisonStatus.MISMATCH:
                diagnostics.append(evidence_issue("Installed ZIP / Binary Identity", "Conflicting Evidence",
                                                  source=smoke_source, platform=platform, host=host))
                if hosts[-1].status is Status.PASSED:
                    hosts[-1] = replace(hosts[-1], status=Status.UNAVAILABLE, issue="Conflicting Evidence")
            if hosts[-1].status is Status.PASSED and chain is ComparisonStatus.UNAVAILABLE:
                diagnostics.append(evidence_issue("Installed Binary Identity", "Missing Required Field",
                                                  source=smoke_source, platform=platform, host=host))
            if binaries and hashes and binaries != hashes:
                binaries = None
            identities.append(HostIdentity(host, filename, digest, binaries, smoke_source, chain))
        if checksum.status is Status.PASSED and not manifest:
            diagnostics.append(evidence_issue("Package Checksums", issues.get((platform, "package-checksums"),
                                                                               "Missing Evidence File"),
                                              source=manifest_source, platform=platform))
        if (rust[-1].status is Status.PASSED or package[3].status is Status.PASSED) and not hashes:
            diagnostics.append(evidence_issue("Binary Identity", issues.get((platform, "binary-identity"),
                                                                             "Missing Required Field"),
                                              source=source("binary-identity"), platform=platform))
        core = observed("Installer Core", "installer-core", phase=True)
        raw_core = record("installer-core") or {}
        recovery = raw_core.get("cross_volume_recovery")
        recovery_availability = Availability.NOT_MEASURED
        recovery_issue = None
        reason = None
        if core.status is Status.PASSED and recovery == {"status": "passed"}:
            recovery_status = Status.PASSED
        elif core.status is Status.PASSED and recovery == {"status": "skipped", "reason": RECOVERY_SKIP}:
            recovery_status, reason = Status.SKIPPED, RECOVERY_SKIP
            recovery_availability = Availability.NOT_EXECUTED
        elif (core.status is Status.UNAVAILABLE and combined.status is Status.SKIPPED
              and not combined.issue and core.issue in ("Missing Evidence File", "Unresolved Producer Attempt")):
            recovery_status = Status.SKIPPED
            recovery_availability = Availability.NOT_EXECUTED
            core = with_evidence(validation("Installer Core", Status.SKIPPED, source=combined.source), core)
        else:
            recovery_status, recovery_issue = Status.UNAVAILABLE, "Invalid Evidence" if raw_core else core.issue
            recovery_availability = Availability.UNAVAILABLE
            if core.status is Status.PASSED:
                core = replace(core, status=Status.UNAVAILABLE, issue="Invalid Evidence")
        recovery_row = validation("Cross-volume Recovery", recovery_status, source=source("installer-core"),
                                  reason=reason, issue=recovery_issue, platform=platform,
                                  duration=measurement(None, source("installer-core"), missing=recovery_availability))
        stats = statistics(record("rust-tests"), source("rust-tests"),
                           workspace_not_executed=rust[3].status is Status.SKIPPED,
                           doc_not_executed=rust[4].status is Status.SKIPPED)
        rust_context = binary.get("environment")
        rust_context = rust_context if isinstance(rust_context, dict) else {}
        rust_values = _fields({**rust_context, **{key: rust_report[key] for key in CLI_ENV
                                                if rust_report.get(key)}}, CLI_ENV)
        rust_skipped = step_result("CLI Runner Environment", jobs.get(cli_job),
                                   "Record runner environment").status is Status.SKIPPED
        package_skipped = combined.status is Status.SKIPPED
        conflicts = {key for key in CLI_ENV if rust_context.get(key) and rust_report.get(key)
                     and rust_context[key] != rust_report[key]}
        if conflicts:
            diagnostics.append(evidence_issue("CLI Runner Environment", "Conflicting Evidence",
                                              source=source("rust-tests"), platform=platform))
            rust_values = tuple(item for item in (rust_values or ()) if item[0] not in conflicts) or None
        elif not rust_skipped and len(rust_values or ()) != len(CLI_ENV):
            diagnostics.append(evidence_issue("CLI Runner Environment",
                                              "Missing Required Field" if rust_values else "Missing Evidence File",
                                              source=source("rust-tests"), platform=platform))
        # A platform-wide Package Runner field is confirmed only when both
        # host ZIP metadata records agree. Retain independent common fields.
        left, right = (dict(item or ()) for item in environments)
        package_values = tuple((key, left[key]) for key in PACKAGE_ENV
                               if key in left and key in right and left[key] == right[key]) or None
        conflicting = any(left[key] != right[key] for key in left.keys() & right.keys())
        if conflicting:
            diagnostics.append(Diagnostic(Category.CONSISTENCY, "Package Runner Environment",
                                          "Host metadata differs", platform=platform))
            diagnostics.append(evidence_issue("Package Runner Environment", "Conflicting Evidence",
                                              source=source("package-metadata-codex"), platform=platform))
        elif not package_skipped and len(package_values or ()) != len(PACKAGE_ENV):
            diagnostics.append(evidence_issue("Package Runner Environment",
                                              "Missing Required Field" if all(environments) else "Missing Evidence File",
                                              source=source("package-metadata-codex"), platform=platform))
        if stats.issue:
            diagnostics.append(evidence_issue("Rust Statistics", issues.get((platform, "rust-tests"), stats.issue),
                                              source=source("rust-tests"), platform=platform))
        artifact_sources = tuple(item for key, item in evidence_sources.items()
                                 if isinstance(key, tuple) and key[0] == platform and item and item.artifact
                                 and key in evidence)
        package_producer = next((source(key) for key in (
            "installer-core", "package-metadata-codex", "package-metadata-claude",
            "installed-host-codex", "installed-host-claude",
        ) if source(key) is not None), None)
        platforms.append(PlatformValidation(
            platform, tuple(rust), package, tuple(hosts), (replace(core, platform=platform), recovery_row, installed),
            checksum, stats, value(rust_values, source("rust-tests"),
                                   missing=Availability.NOT_EXECUTED if rust_skipped else Availability.UNAVAILABLE),
            value(package_values, source("package-metadata-codex"),
                  missing=Availability.NOT_EXECUTED if package_skipped else Availability.UNAVAILABLE),
            value(hashes, source("binary-identity"),
                  missing=Availability.NOT_EXECUTED if rust[-1].status is Status.SKIPPED else Availability.UNAVAILABLE),
            tuple(identities),
            tuple(replace(job_result(label, jobs.get(key), job_sources.get(key)), platform=platform)
                  for label, key in (("CLI Job", cli_job), ("Package Job", package_job), ("Checksum Job", checksum_job))),
            artifact_sources, package_producer,
        ))
    shared = tuple(job_result(label, jobs.get(key), job_sources.get(key)) for label, key in (
        ("Preflight", "preflight"), ("Strict Evidence Gate", "strict-validation-evidence"),
        ("Confirm Base", "confirm-base-validation"),
    ))
    preflight = tuple(step_result(label, jobs.get("preflight"), actual, job_sources.get("preflight"))
                      for label, actual in PREFLIGHT)
    comparisons = consistency(*(item.statistics for item in platforms))
    if shared[1].status is Status.PASSED:
        required = (*preflight, *(row for item in platforms for row in
                     (*item.cli, *item.package, *item.hosts, *item.installer, item.checksum)))
        contradictory = [row for row in required
                         if row.status in (Status.FAILED, Status.CANCELLED, Status.TIMED_OUT)
                         or (row.status is Status.SKIPPED and row.reason != RECOVERY_SKIP)]
        if contradictory or any(item.status is ComparisonStatus.MISMATCH for item in comparisons):
            diagnostics.append(evidence_issue("Strict Evidence Validation", "Conflicting Evidence",
                                              source=shared[1].source))
    return BaseValidation(result, preflight, shared[1], STRICT_SCOPE, tuple(platforms), comparisons, shared), diagnostics
