from hashlib import sha256
import re

from ..models.base import Comparison, RustStatistics, TestCounts
from ..models.provenance import Availability
from ..models.summary import ComparisonStatus
from .status import value


def statistics(report, source, *, workspace_not_executed=False, doc_not_executed=False):
    workspace_missing = Availability.NOT_EXECUTED if workspace_not_executed else Availability.UNAVAILABLE
    doc_missing = Availability.NOT_EXECUTED if doc_not_executed else Availability.UNAVAILABLE
    if not isinstance(report, dict):
        return RustStatistics(value(None, source, missing=workspace_missing), value(None, source, missing=doc_missing),
                              None, None, None if workspace_not_executed and doc_not_executed
                              else "Missing Evidence File")
    tests, doc = report.get("tests"), report.get("doc_tests")
    identity = digest = workspace = docs = None
    issue = "Invalid Evidence"
    counts = dict.fromkeys(("passed", "failed", "skipped"), 0)
    if isinstance(tests, list) and all(
        isinstance(test, dict) and isinstance(test.get("id"), str)
        and test["id"].strip() and "\n" not in test["id"]
        and test.get("outcome") in tuple(counts) for test in tests
    ):
        identifiers = sorted(test["id"] for test in tests)
        for test in tests:
            counts[test["outcome"]] += 1
        recorded = report.get("test_counts")
        expected_digest = sha256("\n".join(identifiers).encode()).hexdigest() if tests else None
        if len(set(identifiers)) != len(identifiers):
            issue = "Duplicate Evidence"
        elif (type(report.get("test_count")) is int and report["test_count"] == len(tests)
              and isinstance(recorded, dict) and recorded == counts
              and all(type(number) is int for number in recorded.values())
              and report.get("test_ids_sha256") == expected_digest):
            workspace = TestCounts(len(tests), *counts.values())
            identity, digest = tuple(identifiers), expected_digest
    if isinstance(doc, dict) and all(type(doc.get(key)) is int and doc[key] >= 0
                                     for key in ("passed", "failed", "ignored")):
        docs = TestCounts(doc["passed"] + doc["failed"] + doc["ignored"],
                          doc["passed"], doc["failed"], doc["ignored"])
    outcomes = tuple(sorted((test["id"], test["outcome"]) for test in tests)) if workspace is not None else ()
    if workspace_not_executed and workspace is not None and workspace.total == 0:
        workspace, identity, digest, outcomes = None, None, None, ()
    if doc_not_executed and docs is not None and docs.total == 0:
        docs = None
    invalid = ((workspace is None and not workspace_not_executed) or (docs is None and not doc_not_executed))
    return RustStatistics(value(workspace, source, missing=workspace_missing),
                          value(docs, source, missing=doc_missing), identity, digest,
                          issue if invalid else None, outcomes)


def consistency(left, right):
    pairs = (
        ("Workspace Test Identity", left.identity, right.identity, "workspace"),
        ("Workspace Test Count", left.workspace.value.total if left.workspace.value else None,
         right.workspace.value.total if right.workspace.value else None, "workspace"),
        ("Workspace Test Outcome Counts", left.workspace.value, right.workspace.value, "workspace"),
        ("Workspace Test Identity Digest", left.digest, right.digest, "workspace"),
        ("Doc Test Count", left.doc.value.total if left.doc.value else None,
         right.doc.value.total if right.doc.value else None, "doc"),
        ("Doc Test Outcome Counts", left.doc.value, right.doc.value, "doc"),
    )
    results = []
    for label, a, b, group in pairs:
        left_group, right_group = getattr(left, group), getattr(right, group)
        if Availability.NOT_EXECUTED in (left_group.availability, right_group.availability):
            status = ComparisonStatus.NOT_EXECUTED
        elif a is None or b is None:
            status = ComparisonStatus.UNAVAILABLE
        else:
            status = ComparisonStatus.MATCHED if a == b else ComparisonStatus.MISMATCH
        only_left = only_right = different = ()
        if status is ComparisonStatus.MISMATCH and label == "Workspace Test Identity":
            only_left = tuple(sorted(set(a) - set(b)))
            only_right = tuple(sorted(set(b) - set(a)))
        if label == "Workspace Test Outcome Counts" and left.workspace.value and right.workspace.value:
            left_outcomes, right_outcomes = dict(left.outcomes), dict(right.outcomes)
            different = tuple(sorted(key for key in left_outcomes.keys() & right_outcomes.keys()
                                     if left_outcomes[key] != right_outcomes[key]))
        results.append(Comparison(label, status, left_group.source, right_group.source, only_left, only_right, different))
    return tuple(results)


def binary_hashes(identity):
    hashes = identity.get("sha256")
    if isinstance(hashes, dict) and set(hashes) == {"work", "skill"} and all(
        isinstance(digest, str) and re.fullmatch(r"[a-f0-9]{64}", digest) for digest in hashes.values()
    ):
        return tuple(sorted(hashes.items()))
    return None
