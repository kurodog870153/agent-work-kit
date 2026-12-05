import json
from dataclasses import dataclass

from ..models.provenance import EvidenceSource


class DuplicateRecord(ValueError):
    pass


def _unique_object(pairs):
    record = {}
    for key, value in pairs:
        if key in record:
            raise DuplicateRecord("Duplicate JSON key")
        record[key] = value
    return record


def _invalid_constant(_):
    raise ValueError("Invalid JSON constant")


def decode_json(payload):
    return json.loads(payload, object_pairs_hook=_unique_object, parse_constant=_invalid_constant)


def json_object(payload):
    record = decode_json(payload)
    if not isinstance(record, dict):
        raise ValueError("Expected a JSON object")
    return record


@dataclass(frozen=True)
class Record:
    data: dict | str | bytes | None = None
    issue: str | None = None
    source: EvidenceSource | None = None


def validate_record(record, expected):
    """Compare only the fields provided by the formal producer contract."""
    if record.data is None:
        return record
    if not isinstance(record.data, dict):
        return Record(issue="Invalid Evidence")
    for field, value in expected.items():
        if field not in record.data:
            return Record(issue="Missing Required Field")
        actual = record.data[field]
        if field in ("run_id", "run_attempt", "producer_attempt"):
            matches = type(actual) in (int, str) and str(actual) == str(value)
        else:
            matches = type(actual) is type(value) and actual == value
        if not matches:
            return Record(issue="Identity Mismatch")
    return record
