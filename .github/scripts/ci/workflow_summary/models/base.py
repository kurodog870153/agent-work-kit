from dataclasses import dataclass

from .provenance import DataValue, EvidenceSource
from .summary import ComparisonStatus
from .validation import Validation


@dataclass(frozen=True)
class TestCounts:
    total: int
    passed: int
    failed: int
    skipped: int


@dataclass(frozen=True)
class RustStatistics:
    workspace: DataValue[TestCounts]
    doc: DataValue[TestCounts]
    identity: tuple[str, ...] | None
    digest: str | None
    issue: str | None = None
    outcomes: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class Comparison:
    name: str
    status: ComparisonStatus
    left: EvidenceSource | None = None
    right: EvidenceSource | None = None
    only_left: tuple[str, ...] = ()
    only_right: tuple[str, ...] = ()
    different_outcomes: tuple[str, ...] = ()


@dataclass(frozen=True)
class HostIdentity:
    host: str
    zip_name: str | None
    zip_sha256: str | None
    binary_hashes: tuple[tuple[str, str], ...] | None
    source: EvidenceSource | None
    chain: ComparisonStatus = ComparisonStatus.UNAVAILABLE


@dataclass(frozen=True)
class PlatformValidation:
    platform: str
    cli: tuple[Validation, ...]
    package: tuple[Validation, ...]
    hosts: tuple[Validation, ...]
    installer: tuple[Validation, ...]
    checksum: Validation
    statistics: RustStatistics
    cli_environment: DataValue[tuple[tuple[str, str], ...]]
    package_environment: DataValue[tuple[tuple[str, str], ...]]
    binary_hashes: DataValue[tuple[tuple[str, str], ...]]
    host_identity: tuple[HostIdentity, ...]
    jobs: tuple[Validation, ...]
    artifact_sources: tuple[EvidenceSource, ...] = ()
    package_producer: EvidenceSource | None = None
    package_python: DataValue[str] | None = None


@dataclass(frozen=True)
class BaseValidation:
    result: Validation
    preflight: tuple[Validation, ...]
    strict_gate: Validation
    strict_scope: tuple[str, ...]
    platforms: tuple[PlatformValidation, ...]
    consistency: tuple[Comparison, ...]
    jobs: tuple[Validation, ...]
    lean_version: str | None = None
    preflight_python: DataValue[str] | None = None
