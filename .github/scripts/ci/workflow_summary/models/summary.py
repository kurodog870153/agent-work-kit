from dataclasses import dataclass
from enum import Enum
from typing import TYPE_CHECKING

from .context import Context
from .provenance import DataValue

if TYPE_CHECKING:
    from .base import BaseValidation
    from .diagnostics import Diagnostic
    from .release import Candidate, Credentials, Publication
    from .validation import ExecutionDuration, Validation


class ValidationStatus(Enum):
    PASSED = "passed"
    FAILED = "failed"
    SKIPPED = "skipped"
    CANCELLED = "cancelled"
    TIMED_OUT = "timed_out"
    UNAVAILABLE = "unavailable"
    NOT_APPLICABLE = "not_applicable"


class ComparisonStatus(Enum):
    MATCHED = "matched"
    MISMATCH = "mismatch"
    UNAVAILABLE = "unavailable"
    NOT_EXECUTED = "not_executed"
    NOT_APPLICABLE = "not_applicable"


class PublicationStatus(Enum):
    NOT_PUBLISHED = "not_published"
    DRAFT = "draft"
    PUBLISHED = "published"
    UNAVAILABLE = "unavailable"


class Completeness(Enum):
    COMPLETE = "complete"
    INCOMPLETE = "incomplete"


@dataclass(frozen=True)
class SummaryData:
    context: Context
    outcome: DataValue[ValidationStatus]
    completeness: Completeness
    overview: tuple["Validation", ...] = ()
    duration: "ExecutionDuration | None" = None
    diagnostics: tuple["Diagnostic", ...] = ()
    base: "BaseValidation | None" = None
    candidate: "Candidate | None" = None
    publication: "Publication | None" = None
    credentials: "Credentials | None" = None
