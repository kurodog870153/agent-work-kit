//! Validate and seal a current formal record; never access the store.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::value::RawValue;
use serde_path_to_error::Segment;
use work_model::{
    CORRECTION_SCHEMA, DISCUSSION_SCHEMA, DigestStatus, DiscussionRecord, DiscussionStatus,
    EXECUTION_SCHEMA, REQUIREMENT_ACCEPTANCE_SCHEMA, Reason, RecordDiagnostic, RecordEnvelope,
    RecordErrorCode, RecordValidation, RequiredText, StoredRecord, TASK_ACCEPTANCE_SCHEMA,
    TASK_SCHEMA, TaskStatus, WorkError,
};

use crate::{correction, discussion, record_digest, task};

/// The opaque JSON is used only for schema selection at the decoding boundary.
/// It is immediately decoded into one of the six fixed formal record types.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RepairInput<'a> {
    #[serde(default, deserialize_with = "optional_digest")]
    digest: Option<String>,
    #[serde(borrow)]
    record: &'a RawValue,
}

fn optional_digest<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct SchemaProbe {
    schema: String,
}

fn escape_pointer(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn diagnostic(code: RecordErrorCode, path: &str, message: &str) -> RecordDiagnostic {
    RecordDiagnostic::new(code, Some(path.to_owned()), message)
}

/// Internally tagged Serde enums buffer their object before decoding the
/// selected variant. A tracked path that stops at such a boundary is not
/// proof of the actual failing inner key (even if the names happen to match).
fn buffered_enum_boundary(path: &str) -> bool {
    matches!(
        path.split('/').collect::<Vec<_>>().as_slice(),
        ["", "record", "conclusions", _, "scope"]
            | [
                "",
                "record",
                "revision",
                "reconfirm_requirements",
                _,
                "scope"
            ]
            | ["", "record", "round_evidence", _, "target"]
            | ["", "record", "round_evidence", _, "confirmed_by", _]
    )
}

fn json_diagnostic(
    error: &serde_json::Error,
    mut path: Option<String>,
    last_key: Option<&str>,
    scope: &str,
) -> RecordDiagnostic {
    use serde_json::error::Category;

    let detail = error.to_string();
    let location = format!(
        "{scope} JSON line {}, column {}",
        error.line(),
        error.column()
    );
    if matches!(
        error.classify(),
        Category::Syntax | Category::Eof | Category::Io
    ) {
        return RecordDiagnostic::new(
            RecordErrorCode::InvalidJson,
            None,
            format!("Invalid JSON at {location}."),
        );
    }
    // The tagged enum visitor may report a field error only after buffering
    // the entire variant. Retain the boundary path for a direct object type
    // error, but never invent a child pointer for a buffered field error.
    let direct_object_error = detail.starts_with("invalid type:")
        && detail
            .rsplit_once(", expected ")
            .is_some_and(|(_, expected)| {
                expected == "a JSON object" || expected.starts_with("a JSON object at line ")
            });
    if path.as_deref().is_some_and(buffered_enum_boundary) && !direct_object_error {
        path = None;
    }
    // serde_path_to_error captures the real map key even when key decoding
    // fails. Never recover an arbitrary key by splitting the error text.
    if detail.starts_with("unknown field `") {
        let confirmed = last_key.is_some_and(|key| {
            let prefix = format!("unknown field `{key}`");
            detail
                .strip_prefix(prefix.as_str())
                .is_some_and(|suffix| suffix.starts_with(", expected "))
        });
        return RecordDiagnostic::new(
            RecordErrorCode::UnknownField,
            if confirmed { path } else { None },
            format!("Unknown field; query the current contract ({location})."),
        );
    }
    // Missing and duplicate fields are emitted by the typed object visitor.
    // The declared field is not an arbitrary key; the tracked path is its
    // containing object, even when the parent field has the same name.
    for (prefix, code, message) in [
        (
            "missing field `",
            RecordErrorCode::MissingField,
            "Missing required field",
        ),
        (
            "duplicate field `",
            RecordErrorCode::DuplicateField,
            "Duplicate field",
        ),
    ] {
        if let Some(rest) = detail.strip_prefix(prefix) {
            let field = rest.split_once('`').and_then(|(field, suffix)| {
                if !field.is_empty()
                    && field
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    && (suffix.is_empty() || suffix.starts_with(" at line "))
                {
                    Some(field)
                } else {
                    None
                }
            });
            if let Some(field) = field {
                if let Some(pointer) = &mut path {
                    pointer.push('/');
                    pointer.push_str(&escape_pointer(field));
                }
                return RecordDiagnostic::new(code, path, format!("{message}: {field}"));
            }
            return RecordDiagnostic::new(code, None, format!("{message} ({location})."));
        }
    }
    let message = if detail.starts_with("record ID must not be empty")
        || detail.starts_with("invalid record ID:")
    {
        "Record ID must contain only non-empty ASCII letters, digits, hyphen or underscore."
            .to_owned()
    } else if detail.starts_with("invalid type:") || detail.starts_with("unknown variant") {
        // The final expected-type clause is supplied by the typed visitor;
        // do not echo the rejected value or the unknown enum variant.
        detail.rsplit_once(", expected ").map_or_else(
            || "JSON does not match the current field type or value constraint.".to_owned(),
            |(_, expected)| {
                let expected = expected.split(" at line ").next().unwrap_or(expected);
                format!("Expected {expected}.")
            },
        )
    } else {
        "JSON does not match the current field type or value constraint.".to_owned()
    };
    RecordDiagnostic::new(
        RecordErrorCode::InvalidType,
        path,
        format!("{message} ({location})"),
    )
}

fn parse<'de, T: Deserialize<'de>>(text: &'de str, prefix: &str) -> Result<T, RecordDiagnostic> {
    let scope = if prefix.is_empty() {
        "envelope"
    } else {
        "record"
    };
    let mut decoder = serde_json::Deserializer::from_str(text);
    let value = serde_path_to_error::deserialize(&mut decoder).map_err(|error| {
        let mut path = Some(prefix.to_owned());
        let mut last_key = None;
        for segment in error.path() {
            let part = match segment {
                Segment::Seq { index } => {
                    last_key = None;
                    index.to_string()
                }
                Segment::Map { key } => {
                    last_key = Some(key.as_str());
                    escape_pointer(key)
                }
                // Enum variants and unknown segments are not JSON keys.
                _ => {
                    path = None;
                    last_key = None;
                    break;
                }
            };
            if let Some(pointer) = &mut path {
                pointer.push('/');
                pointer.push_str(&part);
            }
        }
        json_diagnostic(error.inner(), path, last_key, scope)
    })?;
    decoder
        .end()
        .map_err(|error| json_diagnostic(&error, None, None, scope))?;
    Ok(value)
}

fn parse_record(text: &str) -> Result<(StoredRecord, Option<String>), RecordDiagnostic> {
    if !text.trim_start().starts_with('{') {
        parse::<&RawValue>(text, "")?;
        return Err(diagnostic(
            RecordErrorCode::InvalidType,
            "",
            "Expected a record envelope object.",
        ));
    }
    let input: RepairInput<'_> = parse(text, "")?;
    let raw = input.record.get();
    if !raw.trim_start().starts_with('{') {
        return Err(diagnostic(
            RecordErrorCode::InvalidType,
            "/record",
            "Expected a record object.",
        ));
    }
    let probe: SchemaProbe = parse(raw, "/record")?;
    let record = match probe.schema.as_str() {
        DISCUSSION_SCHEMA => StoredRecord::Discussion(parse(raw, "/record")?),
        CORRECTION_SCHEMA => StoredRecord::Correction(parse(raw, "/record")?),
        TASK_SCHEMA => StoredRecord::Task(parse(raw, "/record")?),
        EXECUTION_SCHEMA => StoredRecord::Execution(parse(raw, "/record")?),
        TASK_ACCEPTANCE_SCHEMA => StoredRecord::TaskAcceptance(parse(raw, "/record")?),
        REQUIREMENT_ACCEPTANCE_SCHEMA => {
            StoredRecord::RequirementAcceptance(parse(raw, "/record")?)
        }
        _ => {
            return Err(diagnostic(
                RecordErrorCode::UnsupportedSchema,
                "/record/schema",
                "Unsupported record schema. Query the current record contracts.",
            ));
        }
    };
    check_snapshot(&record)?;
    Ok((record, input.digest))
}

fn domain_error(error: WorkError) -> RecordDiagnostic {
    // Existing domain messages may contain an input ID; preserve the specific
    // rule but do not echo arbitrary rejected values.
    let message = if error.message.starts_with("duplicate option:") {
        "duplicate option ID".to_owned()
    } else {
        error.message
    };
    RecordDiagnostic::new(
        RecordErrorCode::RuleViolation,
        error
            .diagnostic
            .as_ref()
            .and_then(|item| item.location.as_ref())
            .filter(|location| location.starts_with('/'))
            .cloned(),
        message,
    )
}

fn rule(message: &str) -> WorkError {
    WorkError::new(Reason::RuleViolation, message)
}

fn nonblank(field: &'static str, value: &str) -> Result<(), WorkError> {
    RequiredText::parse(field, value)
        .map(|_| ())
        .map_err(WorkError::from)
}

fn discussion_shape(record: &DiscussionRecord) -> Result<(), WorkError> {
    discussion::check_requests(&record.requests)?;
    if !record.current_state.goal.is_empty() {
        nonblank("goal", &record.current_state.goal)?;
    }
    let mut open = BTreeSet::new();
    for id in &record.open_request_ids {
        if !open.insert(id) || !record.requests.iter().any(|request| &request.id == id) {
            return Err(rule("invalid or duplicate open request ID"));
        }
    }
    task::check_items(&record.current_state.requirements)?;
    task::check_items(&record.current_state.constraints)?;
    let mut decisions = BTreeSet::new();
    for decision in &record.current_state.decisions {
        nonblank("decision.id", &decision.id)?;
        nonblank("decision.text", &decision.text)?;
        if !decisions.insert(&decision.id) {
            return Err(rule("duplicate decision ID"));
        }
    }
    discussion::check_deferrals(&record.current_state)?;
    let mut questions = BTreeSet::new();
    let mut outstanding = false;
    for question in &record.questions {
        if outstanding || !questions.insert(&question.id) {
            return Err(rule(
                "duplicate question or question after an unanswered question",
            ));
        }
        discussion::check_question_shape(question)?;
        if let Some(answer) = &question.answer {
            discussion::check_answer(question, &record.requests, answer)?;
        } else {
            outstanding = true;
        }
    }
    let mut pending = BTreeSet::new();
    for item in &record.pending {
        nonblank("pending.id", &item.id)?;
        nonblank("pending.text", &item.text)?;
        if !pending.insert(&item.id) {
            return Err(rule("duplicate pending ID"));
        }
    }
    let targets = record
        .round_evidence
        .iter()
        .map(|item| item.target.clone())
        .collect();
    discussion::check_evidence(record, &targets, &record.round_evidence)?;
    if record.status == DiscussionStatus::Closed {
        discussion::check_close(record)?;
    }
    if record.version == 1
        && (record.status != DiscussionStatus::Open
            || record.current_state != Default::default()
            || !record.questions.is_empty()
            || !record.pending.is_empty()
            || !record.round_evidence.is_empty()
            || record
                .open_request_ids
                .iter()
                .ne(record.requests.iter().map(|item| &item.id)))
    {
        return Err(rule("invalid initial Discussion snapshot"));
    }
    Ok(())
}

fn snapshot_rules(record: &StoredRecord) -> Result<(), WorkError> {
    match record {
        StoredRecord::Discussion(value) => discussion_shape(value),
        StoredRecord::Correction(value) => {
            if value.version != 1 {
                return Err(rule("a Correction has exactly one version"));
            }
            correction::check_correction(&value.target, &value.statement, &value.reason)
        }
        StoredRecord::Task(value) => {
            task::check_specification(&value.specification, &value.id)?;
            if (value.status == TaskStatus::Retired) != value.retirement.is_some()
                || (value.status != TaskStatus::Open && value.revision.is_some())
                || (value.version == 1
                    && (value.status != TaskStatus::Open || value.revision.is_some()))
            {
                return Err(rule("inconsistent TASK status, revision or retirement"));
            }
            if let Some(revision) = &value.revision {
                nonblank("revision.reason", &revision.reason)?;
                let mut seen = BTreeSet::new();
                for id in &revision.affected_criteria {
                    if !seen.insert(id)
                        || !value
                            .specification
                            .criteria
                            .iter()
                            .any(|item| &item.id == id)
                    {
                        return Err(rule("invalid or duplicate affected criterion"));
                    }
                }
                for impact in &revision.reconfirm_requirements {
                    task::check_requirement_scope(&impact.scope)?;
                }
                if revision
                    .reconfirm_requirements
                    .iter()
                    .collect::<BTreeSet<_>>()
                    .len()
                    != revision.reconfirm_requirements.len()
                {
                    return Err(rule("duplicate requirement impact"));
                }
            }
            if let Some(retirement) = &value.retirement {
                nonblank("retirement.reason", &retirement.reason)?;
            }
            Ok(())
        }
        StoredRecord::Execution(value) => {
            if value.attempts.len() != value.version as usize {
                return Err(rule("Execution needs one attempt per version"));
            }
            let mut seen = BTreeSet::new();
            for attempt in &value.attempts {
                task::check_attempt(attempt)?;
                if !seen.insert(&attempt.id) {
                    return Err(rule("duplicate attempt ID"));
                }
            }
            Ok(())
        }
        StoredRecord::TaskAcceptance(value) => {
            if value.conclusions.len() < value.version as usize {
                return Err(rule("TASK Acceptance needs conclusions for every version"));
            }
            if value.version == 1 {
                task::check_task_conclusion_batch(&value.task_id, &value.conclusions)?;
            } else {
                for conclusion in &value.conclusions {
                    task::check_task_conclusion(&value.task_id, conclusion)?;
                }
            }
            task::check_task_conclusion_order(&value.conclusions)
        }
        StoredRecord::RequirementAcceptance(value) => {
            if value.conclusions.len() != value.version as usize {
                return Err(rule(
                    "Requirement Acceptance needs one conclusion per version",
                ));
            }
            for conclusion in &value.conclusions {
                task::check_requirement_conclusion(conclusion)?;
            }
            Ok(())
        }
    }
}

fn check_snapshot(record: &StoredRecord) -> Result<(), RecordDiagnostic> {
    if record.version() == 0 {
        return Err(diagnostic(
            RecordErrorCode::RuleViolation,
            "/record/version",
            "Version starts at 1.",
        ));
    }
    snapshot_rules(record).map_err(|error| {
        if error.message == "a TASK needs at least one Discussion reference" {
            diagnostic(
                RecordErrorCode::RuleViolation,
                "/record/specification/discussion_refs",
                "A TASK needs at least one Discussion reference.",
            )
        } else {
            domain_error(error)
        }
    })
}

fn canonical_digest(record: &StoredRecord) -> Result<String, RecordDiagnostic> {
    record_digest(record).map_err(|_| {
        RecordDiagnostic::new(
            RecordErrorCode::InvalidRecord,
            None,
            "Cannot encode the current record.",
        )
    })
}

/// Validate single-record invariants, not actual history or external evidence.
pub fn validate_record(text: &str) -> RecordValidation {
    let result = parse_record(text).and_then(|(record, previous)| {
        let digest = canonical_digest(&record)?;
        Ok(match previous {
            None => DigestStatus::Missing,
            Some(value) if value == digest => DigestStatus::Valid,
            Some(_) => DigestStatus::Mismatch,
        })
    });
    match result {
        Ok(digest_status) => RecordValidation {
            valid: true,
            digest_status,
            error: None,
        },
        Err(error) => RecordValidation {
            valid: false,
            digest_status: DigestStatus::NotChecked,
            error: Some(error),
        },
    }
}

/// Regenerate only a formal record integrity digest, never an approval digest.
pub fn seal_record(text: &str) -> Result<RecordEnvelope<StoredRecord>, RecordDiagnostic> {
    let (record, _) = parse_record(text)?;
    let digest = canonical_digest(&record)?;
    Ok(RecordEnvelope { digest, record })
}

#[cfg(test)]
mod tests;
