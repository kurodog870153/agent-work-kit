"""Preview a correction against formal state."""

import json

from ..cli import check, request
from ..records import data_root, get_record, list_ids


def correction_preview(work, root, evidence):
    def send(*command, body):
        return work.ok(*command, "--project-root", root, "--request", "-", stdin=body)
    draft = dict(schema="work-correction-draft-request", id="cor-1",
                 target={"kind": "discussion", "id": "disc-1", "version": 1},
                 statement="first candidate", reason="typo", origin={"source": "user"})
    path = data_root(root) / "preview" / "correction" / "cor-1.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    first = send("correction", "preview", body=request(**draft))
    path.write_text(request(**first), encoding="utf-8")
    draft["statement"] = "reviewed candidate"
    preview = send("correction", "preview", body=request(**draft))
    path.write_text(request(**preview), encoding="utf-8")
    check(list(path.parent.iterdir()) == [path], "duplicate Correction Preview")
    check("cor-1" not in list_ids(work, root, "correction"), "unapproved Correction became formal")
    reviewed = json.loads(path.read_text(encoding="utf-8"))
    apply = dict(schema="work-correction-apply-request", draft=draft,
                 approved_candidate=reviewed["candidate"],
                 reviewed_target_version=reviewed["reviewed_target_version"])
    work.reject("approval_mismatch", "correction", "apply", "--project-root", root, "--request", "-",
                stdin=request(**{**apply, "approved_candidate": first["candidate"]}))
    check(path.exists(), "failed Correction Apply lost Preview")
    send("correction", "apply", body=request(**apply))
    path.unlink()
    check("cor-1" in list_ids(work, root, "correction", "--target-kind", "discussion", "--target-ids", "disc-1"),
          "approved Correction missing from related list")
    correction = get_record(work, root, "correction", "cor-1")
    check(correction["target"] == draft["target"] and correction["statement"] == draft["statement"],
          "Correction lost exact target or approved statement")
    check(get_record(work, root, "discussion", correction["target"]["id"], "requests",
                     version=correction["target"]["version"])["requests"], "Correction target not readable")
    evidence["host_correction_preview"] = True
