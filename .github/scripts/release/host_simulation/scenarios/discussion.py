"""Formal requirement clarification."""

from ..cli import check, request
from ..records import discussion_draft, get_record


def requirement_clarification(work, root, evidence):
    """One question at a time, answers bound to the asked question, resumed by a new process."""
    discussion = discussion_draft("  raw\r\nbody ")
    work.ok("discussion", "create", "--project-root", root, "--request", "-", stdin=request(**discussion))
    original = get_record(work, root, "discussion", discussion["id"], "requests")
    check(original["requests"][0]["text"] == "  raw\r\nbody ", "original request changed")
    question = dict(schema="work-discussion-round-request", id=discussion["id"], expected_version=1,
                    ask={"id": "q1", "text": "Format?", "options": [{"id": "1", "text": "CSV"},
                         {"id": "2", "text": "PDF"}], "recommendation": "1", "reason": "simple"})
    ask = request(**question)
    work.ok("discussion", "round", "--project-root", root, "--request", "-", stdin=ask)

    # A later Host session recovers the open question and its numbered options from the record alone.
    progress = get_record(work, root, "discussion", "disc-1", "questions")
    question = progress["questions"][0]
    check(not question.get("answer"), "recovered question was already answered")
    check(question["id"] == "q1" and [o["text"] for o in question["options"]] == ["CSV", "PDF"], progress)
    # A second question cannot be asked over the open one, and an answer must name a real option.
    work.reject("version_conflict", "discussion", "round", "--project-root", root, "--request", "-", stdin=ask)
    work.reject("rule_violation", "discussion", "round", "--project-root", root, "--request", "-",
                stdin=request(schema="work-discussion-round-request", id="disc-1", expected_version=2,
                              answer={"question_id": "q1", "option_id": "9"}))
    answer = dict(schema="work-discussion-round-request", id=discussion["id"], expected_version=progress["version"],
                  answer={"question_id": question["id"], "option_id": "2"},
                  changes={"decisions": {"add": [{"id": "dec1", "text": "Use PDF"}]}},
                  round_evidence=[{"target": {"kind": "decision", "id": "dec1"},
                                   "confirmed_by": [{"kind": "answer", "id": question["id"]}]}],
                  resolve_requests=["request-1"])
    work.ok("discussion", "round", "--project-root", root, "--request", "-", stdin=request(**answer))
    done = get_record(work, root, "discussion", "disc-1", "questions,current_state,round_evidence")
    check(done["questions"][0]["answer"]["option_id"] == "2", done)
    check(done["current_state"]["decisions"][0]["text"] == "Use PDF", "decision lost")
    check(done["round_evidence"][0]["confirmed_by"] == [{"kind": "answer", "id": "q1"}], "decision evidence lost")
    history = work.ok("discussion", "get", "--project-root", root, "--ids", "disc-1", "--version", "all",
                      "--fields", "current_state")
    check([entry["version"] for entry in history] == [1, 2, 3], history)
    check(not history[1]["current_state"]["decisions"] and history[2]["current_state"]["decisions"],
          "history was rewritten")
    evidence["discussion_versions"] = 3
