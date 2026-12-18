"""Preview a correction against formal state."""

from ..cli import check, request
from ..records import get_record, list_ids


def correction_preview(work, root, evidence):
    def send(*command, body):
        return work.ok(*command, "--project-root", root, "--request", "-", stdin=body)
    draft = dict(schema="work-correction-draft-request", id="cor-1",
                 target={"kind": "discussion", "id": "disc-1", "version": 1},
                 statement="first candidate", reason="typo", origin={"source": "user"})
    first = send("correction", "preview", body=request(**draft))
    draft["statement"] = "reviewed candidate"
    reviewed = send("correction", "preview", body=request(**draft))
    check(first["candidate"] != reviewed["candidate"], "Correction revision did not change the candidate")
    check("cor-1" not in list_ids(work, root, "correction"), "unapproved Correction became formal")
    apply = dict(schema="work-correction-apply-request", draft=draft,
                 approved_candidate=reviewed["candidate"],
                 reviewed_target_version=reviewed["reviewed_target_version"])
    work.reject("approval_mismatch", "correction", "apply", "--project-root", root, "--request", "-",
                stdin=request(**{**apply, "approved_candidate": first["candidate"]}))
    check("cor-1" not in list_ids(work, root, "correction"), "rejected Correction became formal")
    send("correction", "apply", body=request(**apply))
    check("cor-1" in list_ids(work, root, "correction", "--target-kind", "discussion", "--target-ids", "disc-1"),
          "approved Correction missing from related list")
    correction = get_record(work, root, "correction", "cor-1")
    check(correction["target"] == draft["target"] and correction["statement"] == draft["statement"],
          "Correction lost exact target or approved statement")
    check(get_record(work, root, "discussion", correction["target"]["id"], "requests",
                     version=correction["target"]["version"])["requests"], "Correction target not readable")
    evidence["host_correction_preview"] = True
