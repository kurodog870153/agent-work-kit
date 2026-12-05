from dataclasses import dataclass
from datetime import datetime

from .provenance import DataValue, EvidenceSource
from .summary import ValidationStatus


@dataclass(frozen=True)
class Measurement:
    seconds: float
    approximate: bool = False


@dataclass(frozen=True)
class ExecutionDuration:
    started: datetime | None
    generated: datetime
    elapsed: DataValue[Measurement]


@dataclass(frozen=True)
class Validation:
    name: str
    status: ValidationStatus
    duration: DataValue[Measurement]
    source: EvidenceSource | None = None
    reason: str | None = None
    issue: str | None = None
    platform: str | None = None
    host: str | None = None
