//! Pure rules for incremental, evidenced Discussion rounds.

use std::collections::BTreeSet;

use work_model::{
    Answer, DISCUSSION_SCHEMA, DiscussionCreateRequest, DiscussionRecord, DiscussionRoundRequest,
    DiscussionStatus, EvidenceRef, ItemChanges, Pending, Question, Reason, RequiredText,
    RoundEvidence, StateTarget, VersionSummary, WorkError,
};

fn violation(message: impl Into<String>) -> WorkError {
    WorkError::new(Reason::RuleViolation, message)
}

fn require(field: &'static str, value: &str) -> Result<(), WorkError> {
    RequiredText::parse(field, value)
        .map(|_| ())
        .map_err(WorkError::from)
}

/// Build an open Discussion; original inputs are never normalised.
pub fn new_discussion(request: DiscussionCreateRequest) -> Result<DiscussionRecord, WorkError> {
    check_requests(&request.requests)?;
    Ok(DiscussionRecord {
        schema: DISCUSSION_SCHEMA.to_owned(),
        id: request.id,
        version: 1,
        status: DiscussionStatus::Open,
        open_request_ids: request
            .requests
            .iter()
            .map(|input| input.id.clone())
            .collect(),
        requests: request.requests,
        current_state: Default::default(),
        questions: Vec::new(),
        pending: Vec::new(),
        round_evidence: Vec::new(),
    })
}

pub(crate) fn check_requests(requests: &[work_model::RequirementInput]) -> Result<(), WorkError> {
    if requests.is_empty() {
        return Err(violation("a Discussion needs an original request"));
    }
    let mut seen = BTreeSet::new();
    for input in requests {
        require("request.id", &input.id)?;
        require("request.text", &input.text)?;
        if !seen.insert(&input.id) {
            return Err(violation("duplicate request ID"));
        }
    }
    Ok(())
}

pub fn outstanding_question(record: &DiscussionRecord) -> Option<&Question> {
    record
        .questions
        .iter()
        .find(|question| question.answer.is_none())
}

fn check_question(question: &Question, existing: &[Question]) -> Result<(), WorkError> {
    if question.answer.is_some() || existing.iter().any(|item| item.id == question.id) {
        return Err(violation(
            "a new question must have an unused ID and no answer",
        ));
    }
    check_question_shape(question)
}

pub(crate) fn check_question_shape(question: &Question) -> Result<(), WorkError> {
    require("question.id", &question.id)?;
    require("question.text", &question.text)?;
    let mut ids = BTreeSet::new();
    for option in &question.options {
        require("option.id", &option.id)?;
        require("option.text", &option.text)?;
        if !ids.insert(option.id.as_str()) {
            return Err(violation(format!("duplicate option: {}", option.id)));
        }
    }
    if let Some(recommended) = &question.recommendation
        && !ids.contains(recommended.as_str())
    {
        return Err(violation("recommendation must name one of the options"));
    }
    Ok(())
}

pub(crate) fn change_items<T: PartialEq>(
    active: &mut Vec<T>,
    changes: ItemChanges<T>,
    id_of: fn(&T) -> &str,
    text_of: fn(&T) -> &str,
    historical_ids: BTreeSet<String>,
) -> Result<Vec<String>, WorkError> {
    let mut used: BTreeSet<String> = active.iter().map(|item| id_of(item).to_owned()).collect();
    used.extend(historical_ids);
    let mut touched = BTreeSet::new();
    let mut targets = Vec::new();
    for item in changes.add {
        let id = id_of(&item).to_owned();
        require("item.id", &id)?;
        require("item.text", text_of(&item))?;
        if used.contains(&id) || !touched.insert(id.clone()) {
            return Err(violation(format!("item ID was already used: {id}")));
        }
        active.push(item);
        targets.push(id);
    }
    for item in changes.update {
        let id = id_of(&item).to_owned();
        require("item.text", text_of(&item))?;
        if !touched.insert(id.clone()) {
            return Err(violation(format!("duplicate item change: {id}")));
        }
        let previous = active
            .iter_mut()
            .find(|old| id_of(old) == id.as_str())
            .ok_or_else(|| violation(format!("unknown item: {id}")))?;
        if *previous == item {
            return Err(violation(format!("unchanged item: {id}")));
        }
        *previous = item;
        targets.push(id);
    }
    for id in changes.remove {
        if !touched.insert(id.clone()) {
            return Err(violation(format!("duplicate item change: {id}")));
        }
        let position = active
            .iter()
            .position(|item| id_of(item) == id.as_str())
            .ok_or_else(|| violation(format!("unknown item: {id}")))?;
        active.remove(position);
        targets.push(id);
    }
    Ok(targets)
}

pub(crate) fn check_evidence(
    record: &DiscussionRecord,
    targets: &BTreeSet<StateTarget>,
    evidence: &[RoundEvidence],
) -> Result<(), WorkError> {
    let mut seen = BTreeSet::new();
    for entry in evidence {
        match &entry.target {
            StateTarget::Goal => {}
            StateTarget::Requirement { id }
            | StateTarget::Constraint { id }
            | StateTarget::Decision { id } => require("round_evidence.target.id", id)?,
        }
        if !targets.contains(&entry.target)
            || !seen.insert(entry.target.clone())
            || entry.confirmed_by.is_empty()
        {
            return Err(violation(
                "round evidence must cover each changed target exactly once",
            ));
        }
        let mut refs = BTreeSet::new();
        for reference in &entry.confirmed_by {
            let exists = match reference {
                EvidenceRef::Request { id } => record.requests.iter().any(|item| &item.id == id),
                EvidenceRef::Answer { id } => record
                    .questions
                    .iter()
                    .any(|question| &question.id == id && question.answer.is_some()),
            };
            if !exists || !refs.insert(reference) {
                return Err(violation("invalid or duplicate confirmation reference"));
            }
        }
    }
    if &seen != targets {
        return Err(violation("missing evidence for an effective state change"));
    }
    Ok(())
}

pub(crate) fn check_answer(
    question: &Question,
    requests: &[work_model::RequirementInput],
    answer: &Answer,
) -> Result<(), WorkError> {
    if let Some(option) = &answer.option_id
        && !question.options.iter().any(|item| &item.id == option)
    {
        return Err(violation("answer option does not belong to the question"));
    }
    if answer.text.is_some() && answer.request_id.is_some() {
        return Err(violation(
            "answer text and original request reference are mutually exclusive",
        ));
    }
    if let Some(text) = &answer.text {
        require("answer.text", text)?;
    }
    if let Some(id) = &answer.request_id
        && !requests.iter().any(|input| &input.id == id)
    {
        return Err(violation("answer refers to an unknown original request"));
    }
    if answer.option_id.is_none() && answer.text.is_none() && answer.request_id.is_none() {
        return Err(violation(
            "an answer needs an option, text or original request",
        ));
    }
    Ok(())
}

pub(crate) fn check_close(record: &DiscussionRecord) -> Result<(), WorkError> {
    if outstanding_question(record).is_some()
        || record.pending.iter().any(|item| !item.resolved)
        || !record.open_request_ids.is_empty()
    {
        return Err(violation(
            "cannot close with unanswered questions, pending items or open requests",
        ));
    }
    Ok(())
}

pub(crate) fn check_deferrals(state: &work_model::CurrentState) -> Result<(), WorkError> {
    for decision in &state.decisions {
        let mut ids = BTreeSet::new();
        for id in &decision.deferred_requirement_ids {
            if !ids.insert(id) || !state.requirements.iter().any(|item| &item.id == id) {
                return Err(violation(
                    "deferral must name distinct effective requirements",
                ));
            }
        }
    }
    Ok(())
}

/// Apply all changes to an unpublished candidate. Earlier snapshots are used
/// to reject reallocation of removed item IDs, not to reconstruct current state.
pub fn apply_round(
    base: &DiscussionRecord,
    request: DiscussionRoundRequest,
    history: &[DiscussionRecord],
) -> Result<DiscussionRecord, WorkError> {
    if request.expected_version != base.version {
        return Err(WorkError::new(
            Reason::VersionConflict,
            format!(
                "expected version {} but latest is {}",
                request.expected_version, base.version
            ),
        ));
    }
    if request.id != base.id {
        return Err(violation("Discussion identity mismatch"));
    }
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    if request.reopen {
        if base.status != DiscussionStatus::Closed {
            return Err(violation("only a closed Discussion can reopen"));
        }
        next.status = DiscussionStatus::Open;
    } else if base.status == DiscussionStatus::Closed {
        return Err(violation(
            "a closed Discussion must reopen before another round",
        ));
    }

    for input in request.add_requests {
        require("request.id", &input.id)?;
        require("request.text", &input.text)?;
        if next.requests.iter().any(|item| item.id == input.id) {
            return Err(violation("duplicate request ID"));
        }
        next.open_request_ids.push(input.id.clone());
        next.requests.push(input);
    }

    if let Some(answer) = request.answer {
        let question = next
            .questions
            .iter_mut()
            .find(|item| item.id == answer.question_id)
            .ok_or_else(|| violation(format!("unknown question: {}", answer.question_id)))?;
        if question.answer.is_some() {
            return Err(violation("question already answered"));
        }
        let answer = Answer {
            option_id: answer.option_id,
            text: answer.text,
            request_id: answer.request_id,
        };
        check_answer(question, &next.requests, &answer)?;
        question.answer = Some(answer);
    }

    let changes = request.changes;
    let mut targets = BTreeSet::new();
    if let Some(goal) = changes.goal {
        require("goal", &goal)?;
        if next.current_state.goal != goal {
            next.current_state.goal = goal;
            targets.insert(StateTarget::Goal);
        }
    }
    for id in change_items(
        &mut next.current_state.requirements,
        changes.requirements,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|record| record.current_state.requirements.iter())
            .map(|item| item.id.clone())
            .collect(),
    )? {
        targets.insert(StateTarget::Requirement { id });
    }
    for id in change_items(
        &mut next.current_state.constraints,
        changes.constraints,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|record| record.current_state.constraints.iter())
            .map(|item| item.id.clone())
            .collect(),
    )? {
        targets.insert(StateTarget::Constraint { id });
    }
    for id in change_items(
        &mut next.current_state.decisions,
        changes.decisions,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|record| record.current_state.decisions.iter())
            .map(|item| item.id.clone())
            .collect(),
    )? {
        targets.insert(StateTarget::Decision { id });
    }
    check_deferrals(&next.current_state)?;
    check_evidence(&next, &targets, &request.round_evidence)?;
    next.round_evidence = request.round_evidence;

    for id in request.resolve_requests {
        let position = next
            .open_request_ids
            .iter()
            .position(|open| open == &id)
            .ok_or_else(|| violation(format!("request is not open: {id}")))?;
        next.open_request_ids.remove(position);
    }
    for id in request.resolve_pending {
        let item = next
            .pending
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| violation(format!("unknown pending item: {id}")))?;
        if item.resolved {
            return Err(violation(format!("pending item already resolved: {id}")));
        }
        item.resolved = true;
    }
    for item in request.add_pending {
        require("pending.id", &item.id)?;
        require("pending.text", &item.text)?;
        if next.pending.iter().any(|existing| existing.id == item.id) {
            return Err(violation("duplicate pending ID"));
        }
        next.pending.push(Pending {
            id: item.id,
            text: item.text,
            resolved: false,
        });
    }
    if let Some(question) = request.ask {
        if outstanding_question(&next).is_some() {
            return Err(violation("ask one question at a time"));
        }
        check_question(&question, &next.questions)?;
        next.questions.push(question);
    }
    if request.close {
        check_close(&next)?;
        next.status = DiscussionStatus::Closed;
    }
    let mut unchanged = next.clone();
    unchanged.version = base.version;
    unchanged.round_evidence.clone_from(&base.round_evidence);
    if unchanged == *base {
        return Err(WorkError::new(
            Reason::InvalidRequest,
            "the round changes nothing",
        ));
    }
    Ok(next)
}

pub fn summarise(record: &DiscussionRecord) -> VersionSummary {
    VersionSummary {
        version: record.version,
        status: record.status,
        questions: record.questions.len(),
        answers: record
            .questions
            .iter()
            .filter(|question| question.answer.is_some())
            .count(),
        decisions: record.current_state.decisions.len(),
        open_pending: record.pending.iter().filter(|item| !item.resolved).count(),
    }
}

#[cfg(test)]
mod tests;
