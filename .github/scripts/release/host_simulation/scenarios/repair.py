"""Offline repair and preservation of formal record bytes."""

import copy
import json
import sys

from ..cli import check, request
from ..records import data_root, discussion_draft, get_record


def record_repair_scenario(work, scratch, evidence):
    """Reject incompatible data, repair a copy, and read back only a Host-published envelope."""
    start = len(work.calls)
    source = scratch / "repair-source"
    source.mkdir()
    draft = discussion_draft("Preserve this request")
    work.ok("discussion", "create", "--project-root", source, "--request", "-", stdin=request(**draft))
    original = json.loads((data_root(source) / "records/discussion/disc-1/v0001.json").read_text(encoding="utf-8"))
    original["digest"] = "0" * 64
    original["record"]["source_ids"] = ["obsolete"]
    path = scratch / "repair-input.json"
    path.write_text(request(**original), encoding="utf-8")
    before = path.read_bytes()
    formal_root = data_root(scratch)
    check(not formal_root.exists(), "repair scenario must begin without a formal store")
    invalid = work.ok("record", "validate", "--request", path)
    check(not invalid["valid"] and invalid["digest_status"] == "not_checked",
          "incompatible record accepted")
    check(invalid["error"]["code"] == "unknown_field", invalid)
    work.reject("unknown_field", "record", "seal", "--request", path)
    current = copy.deepcopy(original)
    del current["record"]["source_ids"]
    artifact_id = "work-discussion"
    contract = work.ok("describe", "--contract", artifact_id)
    check(contract["contract_id"] == artifact_id and contract["kind"] == "artifact" and
          {field["name"] for field in contract["fields"]} == {"digest", "record"}, "wrong stored contract")
    valid = work.ok("record", "validate", "--request", "-", stdin=request(**current))
    check(valid["valid"] and valid["digest_status"] == "mismatch", valid)
    envelope = work.ok("record", "seal", "--request", "-", stdin=request(**current), schema=artifact_id)
    check(envelope["record"] == current["record"] and envelope["digest"] != current["digest"],
          "Seal changed the original record or did not regenerate the digest")
    validated = work.ok("record", "validate", "--request", "-", stdin=request(**envelope))
    check(validated["valid"] and validated["digest_status"] == "valid", validated)
    check(path.read_bytes() == before and not formal_root.exists(),
          "repair command modified the original input or initialized a formal store")

    # The test Host explicitly writes a separate, isolated copy, not the tool.
    repaired_root = scratch / "repaired-copy"
    target = data_root(repaired_root) / "records" / "discussion" / current["record"]["id"] / "v0001.json"
    target.parent.mkdir(parents=True)
    target.write_text(json.dumps(envelope, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    saved = target.read_bytes()
    shown = get_record(work, repaired_root, "discussion", current["record"]["id"], version=1)
    check(shown == envelope["record"], "normal reader could not read the sealed record")
    def snapshot(directory):
        return {item.relative_to(directory).as_posix(): item.read_bytes() if item.is_file() else None
                for item in directory.rglob("*")}

    before_tree = snapshot(repaired_root)
    work.ok("record", "validate", "--request", target)
    work.ok("record", "seal", "--request", target, schema=artifact_id)
    work.ok("record", "validate", "--request", path)
    work.reject("unknown_field", "record", "seal", "--request", path)
    check(snapshot(repaired_root) == before_tree and target.read_bytes() == saved
          and path.read_bytes() == before and not formal_root.exists(),
          "repair operation modified the published copy or original")
    evidence["host_record_repair"] = {
        "status": "passed",
        "scenario": "Current-contract offline record repair",
        "observed_cli": sorted({f"{command}: exit {code}" for command, code in work.calls[start:]}),
        "assertions": [
            "Incompatible field rejected without Store",
            "Host corrected a copy using the current contract",
            "Mismatch reported independently and regenerated digest validated",
            "Strict formal reader accepted the Host-written isolated envelope",
            "Original input and repaired record unchanged by Validate/Seal",
        ],
    }
    print("[PASS] Host Simulation record repair", file=sys.stderr)
