from dataclasses import dataclass
from enum import Enum
from typing import Generic, TypeVar

T = TypeVar("T")


class Availability(Enum):
    AVAILABLE = "available"
    UNAVAILABLE = "unavailable"
    NOT_EXECUTED = "not_executed"
    NOT_MEASURED = "not_measured"
    NOT_APPLICABLE = "not_applicable"


@dataclass(frozen=True)
class EvidenceSource:
    repository: str
    run_id: int
    commit: str
    attempt: int
    job_id: int | None = None
    artifact: str | None = None
    filename: str | None = None
    platform: str | None = None
    host: str | None = None
    observed_only: bool = False


@dataclass(frozen=True)
class DataValue(Generic[T]):
    availability: Availability
    value: T | None = None
    source: EvidenceSource | None = None

    def __post_init__(self):
        if (self.availability is Availability.AVAILABLE) != (self.value is not None):
            raise ValueError("Only available data can have a value")
