from dataclasses import dataclass
from enum import Enum

from .provenance import EvidenceSource


class Category(Enum):
    FAILURE = "Validation Failures"
    CONSISTENCY = "Consistency Mismatches"
    EVIDENCE = "Evidence Issues"
    ENVIRONMENT = "Environmental Exceptions"


@dataclass(frozen=True)
class Diagnostic:
    category: Category
    scope: str
    reason: str
    source: EvidenceSource | None = None
    platform: str | None = None
    host: str | None = None
