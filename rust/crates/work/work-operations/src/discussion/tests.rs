use super::*;
use work_model::{
    AnswerRequest, Decision, Item, NewPending, QuestionOption, RecordId, RequirementInput,
    StateChanges,
};

fn base() -> DiscussionRecord {
    new_discussion(DiscussionCreateRequest {
        schema: String::new(),
        id: RecordId::parse("d1").unwrap(),
        requests: vec![RequirementInput {
            id: "input".to_owned(),
            text: " raw\r\nrequest ".to_owned(),
        }],
    })
    .unwrap()
}

fn round(version: u32) -> DiscussionRoundRequest {
    DiscussionRoundRequest {
        schema: String::new(),
        id: RecordId::parse("d1").unwrap(),
        expected_version: version,
        add_requests: Vec::new(),
        resolve_requests: Vec::new(),
        answer: None,
        changes: StateChanges::default(),
        round_evidence: Vec::new(),
        add_pending: Vec::new(),
        resolve_pending: Vec::new(),
        ask: None,
        reopen: false,
        close: false,
    }
}

fn question(id: &str) -> Question {
    Question {
        id: id.to_owned(),
        text: "which?".to_owned(),
        options: ["a", "b"]
            .map(|id| QuestionOption {
                id: id.to_owned(),
                text: id.to_owned(),
            })
            .into(),
        recommendation: Some("a".to_owned()),
        reason: None,
        answer: None,
    }
}

fn asked() -> DiscussionRecord {
    let mut request = round(1);
    request.ask = Some(question("q1"));
    apply_round(&base(), request, &[]).unwrap()
}

fn answer_of(question: &str, option: Option<&str>, text: Option<&str>) -> AnswerRequest {
    AnswerRequest {
        question_id: question.to_owned(),
        option_id: option.map(str::to_owned),
        text: text.map(str::to_owned),
        request_id: None,
    }
}

fn item(id: &str, text: &str) -> Item {
    Item {
        id: id.to_owned(),
        text: text.to_owned(),
    }
}

fn evidence(target: StateTarget) -> RoundEvidence {
    RoundEvidence {
        target,
        confirmed_by: vec![work_model::EvidenceRef {
            kind: work_model::EvidenceKind::Request,
            id: "input".to_owned(),
        }],
    }
}

#[test]
fn original_request_is_preserved_verbatim() {
    assert_eq!(base().requests[0].text, " raw\r\nrequest ");
    assert_eq!(base().open_request_ids, ["input"]);
}

#[test]
fn answers_must_match_the_question_and_its_options() {
    let record = asked();
    let answer = |question: &str, option: Option<&str>, text: Option<&str>| {
        let mut request = round(2);
        request.answer = Some(answer_of(question, option, text));
        apply_round(&record, request, &[])
    };
    assert!(answer("q1", Some("b"), None).is_ok());
    assert!(answer("q1", None, Some("free")).is_ok());
    assert!(answer("q9", Some("a"), None).is_err());
    assert!(answer("q1", Some("zzz"), None).is_err());
    assert!(answer("q1", None, None).is_err());
    assert!(answer("q1", None, Some("  ")).is_err());
}

#[test]
fn a_question_is_answered_once_and_one_is_asked_at_a_time() {
    let record = asked();
    let mut again = round(2);
    again.ask = Some(question("q2"));
    assert!(apply_round(&record, again, &[]).is_err());
    let mut both = round(2);
    both.answer = Some(answer_of("q1", Some("a"), None));
    both.ask = Some(question("q2"));
    let answered = apply_round(&record, both, &[]).unwrap();
    assert_eq!(outstanding_question(&answered).unwrap().id, "q2");
    let mut twice = round(3);
    twice.answer = Some(answer_of("q1", Some("b"), None));
    assert!(apply_round(&answered, twice, &[]).is_err());
}

#[test]
fn mixed_input_is_referenced_instead_of_copied_into_answer() {
    let record = asked();
    let mut request = round(2);
    request.add_requests.push(RequirementInput {
        id: "input-2".to_owned(),
        text: "b; add export".to_owned(),
    });
    let mut answer = answer_of("q1", Some("b"), None);
    answer.request_id = Some("input-2".to_owned());
    request.answer = Some(answer);
    let next = apply_round(&record, request, &[]).unwrap();
    assert_eq!(next.requests.len(), 2);
    let answer = next.questions[0].answer.as_ref().unwrap();
    assert_eq!(answer.request_id.as_deref(), Some("input-2"));
    assert!(answer.text.is_none());
    assert!(record.questions[0].answer.is_none());
}

#[test]
fn versions_must_match_and_rounds_must_change_something() {
    assert_eq!(
        apply_round(&base(), round(7), &[]).unwrap_err().reason,
        Reason::VersionConflict
    );
    assert_eq!(
        apply_round(&base(), round(1), &[]).unwrap_err().reason,
        Reason::InvalidRequest
    );
}

#[test]
fn incremental_state_preserves_unaffected_items_and_requires_evidence() {
    let mut first = round(1);
    first.changes.goal = Some("delivery".to_owned());
    first.changes.requirements.add.push(item("r1", "first"));
    first.changes.constraints.add.push(item("c1", "safe"));
    first.round_evidence = vec![
        evidence(StateTarget::Goal),
        evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }),
        evidence(StateTarget::Constraint {
            id: "c1".to_owned(),
        }),
    ];
    let first_record = apply_round(&base(), first, &[]).unwrap();
    let mut second = round(2);
    second
        .changes
        .requirements
        .update
        .push(item("r1", "revised"));
    assert!(apply_round(&first_record, second.clone(), &[]).is_err());
    second
        .round_evidence
        .push(evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }));
    let revised = apply_round(&first_record, second, &[]).unwrap();
    assert_eq!(revised.current_state.requirements, [item("r1", "revised")]);
    assert_eq!(
        revised.current_state.constraints,
        first_record.current_state.constraints
    );
    assert_eq!(revised.round_evidence.len(), 1);
    assert_eq!(
        first_record.current_state.requirements,
        [item("r1", "first")]
    );

    let mut remove = round(3);
    remove.changes.requirements.remove.push("r1".to_owned());
    remove
        .round_evidence
        .push(evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }));
    let removed = apply_round(&revised, remove, &[]).unwrap();
    let mut reuse = round(4);
    reuse.changes.requirements.add.push(item("r1", "new"));
    reuse
        .round_evidence
        .push(evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }));
    assert!(apply_round(&removed, reuse, &[revised]).is_err());
}

#[test]
fn pending_deferral_close_and_reopen_follow_their_rules() {
    let mut request = round(1);
    request.add_pending.push(NewPending {
        id: "p1".to_owned(),
        text: "later".to_owned(),
    });
    request
        .changes
        .requirements
        .add
        .push(item("r1", "deferred delivery"));
    request.changes.decisions.add.push(Decision {
        id: "dec1".to_owned(),
        text: "later".to_owned(),
        deferred_requirement_ids: vec!["r1".to_owned()],
    });
    request.round_evidence = vec![
        evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }),
        evidence(StateTarget::Decision {
            id: "dec1".to_owned(),
        }),
    ];
    let record = apply_round(&base(), request, &[]).unwrap();
    assert_eq!(
        record.pending.iter().filter(|item| !item.resolved).count(),
        1
    );
    assert_eq!(record.current_state.requirements.len(), 1);
    let mut close = round(2);
    close.close = true;
    assert!(apply_round(&record, close, &[]).is_err());
    let mut resolve = round(2);
    resolve.resolve_pending.push("p1".to_owned());
    resolve.resolve_requests.push("input".to_owned());
    resolve.close = true;
    let closed = apply_round(&record, resolve, &[]).unwrap();
    assert_eq!(closed.status, DiscussionStatus::Closed);
    assert!(apply_round(&closed, round(3), &[]).is_err());
    let mut reopen = round(3);
    reopen.reopen = true;
    let opened = apply_round(&closed, reopen, &[]).unwrap();
    assert_eq!(opened.status, DiscussionStatus::Open);
    assert_eq!(opened.current_state, closed.current_state);
}

#[test]
fn explicit_request_can_be_confirmed_and_closed_without_questions() {
    let original = base();
    let mut request = round(1);
    request.changes.goal = Some("deliver".to_owned());
    request.changes.requirements.add.push(item("r1", "deliver"));
    request.round_evidence = vec![
        evidence(StateTarget::Goal),
        evidence(StateTarget::Requirement {
            id: "r1".to_owned(),
        }),
    ];
    request.resolve_requests.push("input".to_owned());
    request.close = true;
    let closed = apply_round(&original, request, &[]).unwrap();
    assert_eq!(closed.status, DiscussionStatus::Closed);
    assert!(closed.questions.is_empty());
    assert!(closed.open_request_ids.is_empty());
    assert_eq!(closed.requests, original.requests);
    assert_eq!(original.status, DiscussionStatus::Open);
}

#[test]
fn external_information_cannot_be_claimed_as_user_request_evidence() {
    let original = base();
    let mut request = round(1);
    request.changes.goal = Some("deliver".to_owned());
    request.round_evidence.push(RoundEvidence {
        target: StateTarget::Goal,
        confirmed_by: vec![work_model::EvidenceRef {
            kind: work_model::EvidenceKind::Request,
            id: "external-file".to_owned(),
        }],
    });
    assert_eq!(
        apply_round(&original, request, &[]).unwrap_err().reason,
        Reason::RuleViolation
    );
    assert_eq!(original.version, 1);
}

#[test]
fn supplemental_requests_preserve_original_order_and_text() {
    let original = base();
    let mut request = round(1);
    request.add_requests.push(RequirementInput {
        id: "input-2".to_owned(),
        text: "  follow-up\r\n  ".to_owned(),
    });
    let next = apply_round(&original, request, &[]).unwrap();
    assert_eq!(next.requests[0], original.requests[0]);
    assert_eq!(next.requests[1].id, "input-2");
    assert_eq!(next.requests[1].text, "  follow-up\r\n  ");
    assert_eq!(next.open_request_ids, ["input", "input-2"]);
    let mut duplicate = round(2);
    duplicate.add_requests.push(original.requests[0].clone());
    assert!(apply_round(&next, duplicate, &[]).is_err());
    assert_eq!(original.requests.len(), 1);
}
