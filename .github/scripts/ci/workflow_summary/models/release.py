from dataclasses import dataclass
from enum import Enum

from .provenance import DataValue, EvidenceSource
from .summary import ComparisonStatus, PublicationStatus
from .validation import Validation


class VersionChange(Enum):
    MAJOR = "major"
    MINOR = "minor"
    PATCH = "patch"
    PRERELEASE = "prerelease"
    UNCHANGED = "unchanged"
    OTHER = "other"
    UNAVAILABLE = "unavailable"


@dataclass(frozen=True)
class Version:
    baseline: str | None
    candidate: str | None
    change: VersionChange


@dataclass(frozen=True)
class Candidate:
    result: Validation
    validation: Validation
    job: Validation
    scope: tuple[str, ...]
    baseline_commit: str | None
    project: Version
    rust: Version
    tag: str | None
    metadata_path: str | None
    title: str | None


@dataclass(frozen=True)
class VerificationCount:
    observed: int
    passed: int
    expected: int


@dataclass(frozen=True)
class ReleaseAsset:
    name: str
    digest: ComparisonStatus
    attestation: Validation
    asset: Validation
    integrity: Validation
    expected_sha256: str | None
    actual_sha256: str | None


@dataclass(frozen=True)
class Publication:
    status: PublicationStatus
    jobs: tuple[Validation, ...]
    assets: tuple[ReleaseAsset, ...]
    downloader_checks: tuple[Validation, ...]
    verification_checks: tuple[Validation, ...]
    digest_matches: DataValue[VerificationCount]
    attestations: DataValue[VerificationCount]
    downloader_urls: DataValue[VerificationCount]
    failure_records: DataValue[int]
    tag: str | None
    baseline: str | None
    included_commits: int | None
    sources: tuple[str, ...]
    url: str | None
    content_source: EvidenceSource | None
    signed_source: EvidenceSource | None
    verification_source: EvidenceSource | None


@dataclass(frozen=True)
class Credentials:
    result: Validation
    scope: tuple[str, ...]
