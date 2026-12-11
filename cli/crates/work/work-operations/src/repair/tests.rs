use super::*;
use crate::{encode, unseal};
use work_model::{
    CORRECTION_SCHEMA, DISCUSSION_SCHEMA, EXECUTION_SCHEMA, REQUIREMENT_ACCEPTANCE_SCHEMA,
    TASK_ACCEPTANCE_SCHEMA, TASK_SCHEMA,
};

#[test]
fn evidence_ref_preserves_formal_discussion_bytes_and_digest() {
    // This canonical fragment uses the original internally tagged wire form.
    let previous_evidence = r#"[
    {
      "target": {
        "kind": "goal"
      },
      "confirmed_by": [
        {
          "kind": "request",
          "id": "R01"
        },
        {
          "kind": "answer",
          "id": "q1"
        }
      ]
    }
  ]"#;
    let mut record: work_model::RecordEnvelope<DiscussionRecord> =
        crate::decode(&DISCUSSION.replacen('{', r#"{"digest":"unused","#, 1)).unwrap();
    let baseline = crate::encode(&record.record).unwrap().replace(
        r#""round_evidence": []"#,
        &format!(r#""round_evidence": {previous_evidence}"#),
    );
    record.record = crate::decode(&baseline).unwrap();
    assert_eq!(crate::encode(&record.record).unwrap(), baseline);
    let expected_digest = crate::digest(baseline.as_bytes());
    assert_eq!(
        crate::record_digest(&record.record).unwrap(),
        expected_digest
    );
    let sealed = crate::seal(&record.record).unwrap();
    let restored: DiscussionRecord = crate::unseal(&sealed).unwrap();
    assert_eq!(restored, record.record);
    for invalid in [
        r#"["request", "R01"]"#,
        r#"{"kind":"request","id":"R01","extra":false}"#,
        r#"{"kind":"request","id":"R01","id":"R02"}"#,
        r#"{"kind":"unknown","id":"R01"}"#,
    ] {
        let invalid_record = baseline.replace(
            r#"{
          "kind": "request",
          "id": "R01"
        }"#,
            invalid,
        );
        assert!(
            crate::decode::<DiscussionRecord>(&invalid_record).is_err(),
            "{invalid}"
        );
    }
}

const DISCUSSION: &str = r#"{"record":{"schema":"work-discussion","id":"d1","version":1,"status":"open","requests":[{"id":"R01","text":"  original\n"}],"current_state":{"goal":"","requirements":[],"constraints":[],"decisions":[]},"open_request_ids":["R01"],"questions":[],"pending":[],"round_evidence":[]}}"#;
const CORRECTION: &str = r#"{"record":{"schema":"work-correction","id":"cor-1","version":1,"target":{"kind":"discussion","id":"disc-1","version":1},"statement":"Correct evidence.","reason":"Typo.","origin":{"source":"user"}}}"#;
const TASK: &str = r#"{"record":{"schema":"work-task","id":"task-1","version":1,"specification":{"title":"Report","goal":"Export report","discussion_refs":[{"id":"disc-1","version":1,"requirements":[],"constraints":[],"decisions":[]}],"deliverables":[{"id":"d1","text":"PDF"}],"constraints":[],"decisions":[],"dependencies":[],"criteria":[{"id":"c1","text":"PDF opens","deliverable_ids":["d1"]}]},"status":"open"}}"#;
const EXECUTION: &str = r#"{"record":{"schema":"work-execution","id":"exec-1","version":1,"task_id":"task-1","attempts":[{"anomalies":[],"changes":[],"evidence":[],"id":"a1","result":"succeeded","task_version":1,"verification":[]}]}}"#;
const TASK_ACCEPTANCE: &str = r#"{"record":{"schema":"work-task-acceptance","id":"ta-1","version":1,"task_id":"task-1","conclusions":[{"correction_refs":[],"criterion_id":"c1","evidence":"PDF opens.","origin":{"source":"user"},"task_version":1,"verdict":"passed"}]}}"#;
const REQUIREMENT_ACCEPTANCE: &str = r#"{"record":{"schema":"work-requirement-acceptance","id":"ra-1","version":1,"discussion_id":"disc-1","conclusions":[{"correction_refs":[],"discussion_version":1,"evidence":"Verified.","origin":{"source":"user"},"scope":{"kind":"discussion"},"task_refs":[],"verdict":"passed"}]}}"#;

#[test]
fn digest_status_and_round_trip_preserve_request_text() {
    assert_eq!(
        validate_record(DISCUSSION).digest_status,
        DigestStatus::Missing
    );
    let sealed = seal_record(DISCUSSION).unwrap();
    let text = encode(&sealed).unwrap();
    assert_eq!(validate_record(&text).digest_status, DigestStatus::Valid);
    let record: DiscussionRecord = unseal(&text).unwrap();
    assert_eq!(record.requests[0].text, "  original\n");
    let wrong = text.replace(&sealed.digest, "stale");
    assert_eq!(
        validate_record(&wrong).digest_status,
        DigestStatus::Mismatch
    );
    assert!(unseal::<DiscussionRecord>(&wrong).is_err());
    assert_eq!(seal_record(&wrong).unwrap(), sealed);
    assert!(unseal::<DiscussionRecord>(DISCUSSION).is_err());
}

#[test]
fn malformed_unknown_and_nested_invalid_input_is_rejected() {
    for input in [
        "{",
        "[]",
        r#"{"record":{"schema":"work-source"}}"#,
        r#"{"record":{}}"#,
    ] {
        let result = validate_record(input);
        assert!(!result.valid);
        assert_eq!(result.digest_status, DigestStatus::NotChecked);
        assert!(result.error.is_some());
        assert!(seal_record(input).is_err());
    }
    let invalid = DISCUSSION.replace(r#""text":"  original\n""#, r#""text":9"#);
    let error = validate_record(&invalid).error.unwrap();
    assert_eq!(error.path.as_deref(), Some("/record/requests/0/text"));
    let unknown = DISCUSSION.replace(r#""version":1"#, r#""version":1,"source_ids":[]"#);
    let error = validate_record(&unknown).error.unwrap();
    assert_eq!(error.code, RecordErrorCode::UnknownField);
    assert_eq!(error.path.as_deref(), Some("/record/source_ids"));
    let invalid = DISCUSSION.replace(
        r#""open_request_ids":["R01"]"#,
        r#""open_request_ids":["bad"]"#,
    );
    assert!(!validate_record(&invalid).valid);
}

fn example(schema: &str) -> String {
    match schema {
        DISCUSSION_SCHEMA => DISCUSSION,
        CORRECTION_SCHEMA => CORRECTION,
        TASK_SCHEMA => TASK,
        EXECUTION_SCHEMA => EXECUTION,
        TASK_ACCEPTANCE_SCHEMA => TASK_ACCEPTANCE,
        REQUIREMENT_ACCEPTANCE_SCHEMA => REQUIREMENT_ACCEPTANCE,
        other => panic!("unknown artifact contract {other}"),
    }
    .to_owned()
}

fn reject(text: &str, code: RecordErrorCode, path: Option<&str>) {
    let result = validate_record(text);
    assert!(!result.valid, "{text}");
    assert_eq!(result.digest_status, DigestStatus::NotChecked);
    let error = result.error.unwrap();
    assert_eq!(error.code, code, "{error:?}");
    assert_eq!(error.path.as_deref(), path, "{error:?}");
    assert_eq!(seal_record(text).unwrap_err(), error);
}

fn reject_rule(record: StoredRecord) {
    let text = encode(&RecordEnvelope {
        digest: "old".to_owned(),
        record,
    })
    .unwrap();
    let result = validate_record(&text);
    assert!(!result.valid, "{text}");
    assert_eq!(result.digest_status, DigestStatus::NotChecked);
    assert_eq!(result.error.unwrap().code, RecordErrorCode::RuleViolation);
    assert!(seal_record(&text).is_err());
}

#[test]
fn all_formal_records_round_trip_with_the_normal_typed_reader() {
    macro_rules! round_trip {
        ($schema:expr, $record:ty) => {{
            let input = example($schema);
            let invalid_version = input.replace("\"version\":1", "\"version\":0");
            assert_ne!(invalid_version, input);
            reject(
                &invalid_version,
                RecordErrorCode::RuleViolation,
                Some("/record/version"),
            );
            let sealed = seal_record(&input).unwrap();
            assert_eq!(sealed.artifact_id(), $schema);
            let text = encode(&sealed).unwrap();
            let contract = StoredRecordSchema::contracts()
                .unwrap()
                .into_iter()
                .find(|contract| contract.description.id == sealed.artifact_id())
                .unwrap();
            let value = serde_json::from_str(&text).unwrap();
            assert!(contract.schema.matches(&value));
            let record: $record = unseal(&text).unwrap();
            assert_eq!(crate::seal(&record).unwrap(), text);
            assert_eq!(validate_record(&text).digest_status, DigestStatus::Valid);
            let mut changed = sealed.clone();
            changed.digest = "mismatch".to_owned();
            let changed = encode(&changed).unwrap();
            assert!(unseal::<$record>(&changed).is_err());
            assert_eq!(seal_record(&changed).unwrap(), sealed);
            assert!(
                unseal::<$record>(&format!(
                    "{{\"record\":{}}}",
                    serde_json::to_string(&record).unwrap()
                ))
                .is_err()
            );
        }};
    }
    round_trip!(DISCUSSION_SCHEMA, DiscussionRecord);
    round_trip!(CORRECTION_SCHEMA, work_model::CorrectionRecord);
    round_trip!(TASK_SCHEMA, work_model::TaskRecord);
    round_trip!(EXECUTION_SCHEMA, work_model::ExecutionRecord);
    round_trip!(TASK_ACCEPTANCE_SCHEMA, work_model::TaskAcceptanceRecord);
    round_trip!(
        REQUIREMENT_ACCEPTANCE_SCHEMA,
        work_model::RequirementAcceptanceRecord
    );
}

#[test]
fn invalid_domains_for_each_formal_kind_and_valid_repeated_history() {
    let mut discussion = seal_record(&example(DISCUSSION_SCHEMA)).unwrap().record;
    if let StoredRecord::Discussion(value) = &mut discussion {
        value.version = 2;
        value.round_evidence.push(work_model::RoundEvidence {
            target: work_model::StateTarget::Requirement { id: String::new() },
            confirmed_by: vec![work_model::EvidenceRef {
                kind: work_model::EvidenceKind::Request,
                id: value.requests[0].id.clone(),
            }],
        });
    }
    reject_rule(discussion);

    let mut correction = seal_record(&example(CORRECTION_SCHEMA)).unwrap().record;
    if let StoredRecord::Correction(value) = &mut correction {
        value.target.kind = work_model::RecordKind::Correction;
    }
    reject_rule(correction);

    let mut task = seal_record(&example(TASK_SCHEMA)).unwrap().record;
    if let StoredRecord::Task(value) = &mut task {
        value.specification.discussion_refs.clear();
    }
    reject_rule(task);

    let mut task = seal_record(&example(TASK_SCHEMA)).unwrap().record;
    if let StoredRecord::Task(value) = &mut task {
        value.version = 2;
        value.revision = Some(work_model::Revision {
            reason: "revise".to_owned(),
            affected_criteria: Vec::new(),
            reconfirm_requirements: vec![work_model::RequirementImpact {
                discussion_id: value.specification.discussion_refs[0].id.clone(),
                scope: work_model::RequirementScope::Requirement {
                    requirement_id: String::new(),
                },
            }],
        });
    }
    reject_rule(task);

    let mut execution = seal_record(&example(EXECUTION_SCHEMA)).unwrap().record;
    if let StoredRecord::Execution(value) = &mut execution {
        value.attempts[0].id.clear();
    }
    reject_rule(execution);

    let mut acceptance = seal_record(&example(TASK_ACCEPTANCE_SCHEMA))
        .unwrap()
        .record;
    if let StoredRecord::TaskAcceptance(value) = &mut acceptance {
        value.conclusions.push(value.conclusions[0].clone());
    }
    reject_rule(acceptance.clone());
    if let StoredRecord::TaskAcceptance(value) = &mut acceptance {
        value.version = 2;
    }
    let text = encode(&RecordEnvelope {
        digest: "old".to_owned(),
        record: acceptance,
    })
    .unwrap();
    assert!(
        validate_record(&text).valid,
        "repeat across append batches is legal"
    );

    let mut mixed = seal_record(&example(TASK_ACCEPTANCE_SCHEMA))
        .unwrap()
        .record;
    if let StoredRecord::TaskAcceptance(value) = &mut mixed {
        let mut next = value.conclusions[0].clone();
        next.criterion_id = "c2".to_owned();
        next.task_version = 2;
        value.conclusions.push(next);
    }
    reject_rule(mixed);

    let mut requirement = seal_record(&example(REQUIREMENT_ACCEPTANCE_SCHEMA))
        .unwrap()
        .record;
    if let StoredRecord::RequirementAcceptance(value) = &mut requirement {
        value.conclusions[0].scope = work_model::RequirementScope::Requirement {
            requirement_id: String::new(),
        };
    }
    reject_rule(requirement);
}

#[test]
fn rejects_positional_nested_objects_and_incompatible_fields() {
    let current_state = DISCUSSION.replace(
        r#""current_state":{"goal":"","requirements":[],"constraints":[],"decisions":[]}"#,
        r#""current_state":["",[],[],[]]"#,
    );
    reject(
        &current_state,
        RecordErrorCode::InvalidType,
        Some("/record/current_state"),
    );
    let requests = DISCUSSION.replace(
        r#"{"id":"R01","text":"  original\n"}"#,
        r#"["R01","  original\n"]"#,
    );
    reject(
        &requests,
        RecordErrorCode::InvalidType,
        Some("/record/requests/0"),
    );

    for (schema, field, before, after, path) in [
        (
            CORRECTION_SCHEMA,
            "origin",
            r#""origin":{"source":"user"}"#,
            r#""origin":["user"]"#,
            "/record/origin",
        ),
        (
            TASK_SCHEMA,
            "deliverables",
            r#""deliverables":[{"id":"d1","text":"PDF"}]"#,
            r#""deliverables":[["d1","PDF"]]"#,
            "/record/specification/deliverables/0",
        ),
        (
            EXECUTION_SCHEMA,
            "attempts",
            r#""attempts":[{"anomalies":[],"changes":[],"evidence":[],"id":"a1","result":"succeeded","task_version":1,"verification":[]}]"#,
            r#""attempts":[["a1",1,"succeeded",[],[],[],[]]]"#,
            "/record/attempts/0",
        ),
        (
            TASK_ACCEPTANCE_SCHEMA,
            "origin",
            r#""origin":{"source":"user"}"#,
            r#""origin":["user"]"#,
            "/record/conclusions/0/origin",
        ),
        (
            REQUIREMENT_ACCEPTANCE_SCHEMA,
            "scope",
            r#""scope":{"kind":"discussion"}"#,
            r#""scope":["discussion"]"#,
            "/record/conclusions/0/scope",
        ),
    ] {
        let input = example(schema);
        let invalid = input.replace(before, after);
        assert_ne!(input, invalid, "{schema}/{field}");
        reject(&invalid, RecordErrorCode::InvalidType, Some(path));
    }
    for field in ["source_ids", "link_sources"] {
        let invalid =
            DISCUSSION.replace(r#""version":1"#, &format!("\"version\":1,\"{field}\":[]"));
        let pointer = format!("/record/{field}");
        reject(&invalid, RecordErrorCode::UnknownField, Some(&pointer));
    }
    let task = example(TASK_SCHEMA);
    let invalid = task.replace(
        r#""specification":{"#,
        r#""specification":{"link_sources":[],"#,
    );
    assert_ne!(task, invalid);
    reject(
        &invalid,
        RecordErrorCode::UnknownField,
        Some("/record/specification/link_sources"),
    );
}

#[test]
fn diagnostics_use_tracked_keys_and_do_not_echo_rejected_values() {
    let special = DISCUSSION.replace(r#""version":1"#, r#""version":1,"a~/`b":0"#);
    reject(
        &special,
        RecordErrorCode::UnknownField,
        Some("/record/a~0~1`b"),
    );
    let duplicate = DISCUSSION.replace(r#""version":1"#, r#""version":1,"version":1"#);
    reject(
        &duplicate,
        RecordErrorCode::DuplicateField,
        Some("/record/version"),
    );
    let missing = DISCUSSION.replace(r#""goal":"","#, "");
    reject(
        &missing,
        RecordErrorCode::MissingField,
        Some("/record/current_state/goal"),
    );
    let missing = DISCUSSION.replace(r#","text":"  original\n""#, "");
    reject(
        &missing,
        RecordErrorCode::MissingField,
        Some("/record/requests/0/text"),
    );
    let invalid = DISCUSSION.replace(r#""id":"d1""#, r#""id":"private/value""#);
    reject(&invalid, RecordErrorCode::InvalidType, Some("/record/id"));
    let error = validate_record(&invalid).error.unwrap();
    assert!(error.message.contains("Record ID"));
    assert!(!error.message.contains("private/value"));
    let invalid = DISCUSSION.replace(r#""version":1"#, r#""version":"private-secret""#);
    let error = validate_record(&invalid).error.unwrap();
    assert_eq!(error.code, RecordErrorCode::InvalidType);
    assert_eq!(error.path.as_deref(), Some("/record/version"));
    assert!(error.message.contains("record JSON line"));
    assert!(!error.message.contains("private-secret"));
    let two_errors = DISCUSSION.replace(r#""id":"d1""#, r#""id":"private/value","unexpected":1"#);
    let first = validate_record(&two_errors).error.unwrap();
    assert_eq!(first.code, RecordErrorCode::InvalidType);
    assert_eq!(first.path.as_deref(), Some("/record/id"));
    let malformed = validate_record("{").error.unwrap();
    assert_eq!(malformed.code, RecordErrorCode::InvalidJson);
    assert_eq!(malformed.path, None);
    let null_digest = DISCUSSION.replacen("{", "{\"digest\":null,", 1);
    reject(&null_digest, RecordErrorCode::InvalidType, Some("/digest"));
    let invalid = DISCUSSION.replacen("{", "{\"extra\":true,", 1);
    reject(&invalid, RecordErrorCode::UnknownField, Some("/extra"));
    let duplicate = DISCUSSION.replacen("{", "{\"record\":{},", 1);
    reject(&duplicate, RecordErrorCode::DuplicateField, Some("/record"));
    let bare = DISCUSSION
        .strip_prefix("{\"record\":")
        .unwrap()
        .strip_suffix('}')
        .unwrap();
    assert!(!validate_record(bare).valid);
    reject(
        r#"{"digest":"x"}"#,
        RecordErrorCode::MissingField,
        Some("/record"),
    );
}

#[test]
fn acceptance_reference_versions_owner_and_history_order() {
    use work_model::{RecordId, RecordKind, RecordRef};

    let mut acceptance = seal_record(&example(TASK_ACCEPTANCE_SCHEMA))
        .unwrap()
        .record;
    let StoredRecord::TaskAcceptance(value) = &mut acceptance else {
        unreachable!();
    };
    value.conclusions[0].correction_refs.push(RecordRef {
        kind: RecordKind::Correction,
        id: RecordId::parse("cor-1").unwrap(),
        version: 2,
    });
    reject_rule(acceptance.clone());

    let StoredRecord::TaskAcceptance(value) = &mut acceptance else {
        unreachable!();
    };
    value.conclusions[0].correction_refs[0].version = 1;
    value.conclusions[0].dependency_refs.push(RecordRef {
        kind: RecordKind::Task,
        id: value.task_id.clone(),
        version: 1,
    });
    reject_rule(acceptance.clone());

    let StoredRecord::TaskAcceptance(value) = &mut acceptance else {
        unreachable!();
    };
    value.conclusions[0].dependency_refs[0].id = RecordId::parse("prerequisite").unwrap();
    value.conclusions[0].dependency_refs[0].version = 0;
    reject_rule(acceptance.clone());

    let StoredRecord::TaskAcceptance(value) = &mut acceptance else {
        unreachable!();
    };
    value.conclusions[0].dependency_refs[0].version = 1;
    value.version = 2;
    value.conclusions.push(value.conclusions[0].clone());
    value.conclusions[1].task_version = 2;
    let valid = encode(&RecordEnvelope {
        digest: "old".to_owned(),
        record: acceptance.clone(),
    })
    .unwrap();
    assert!(validate_record(&valid).valid);
    assert!(seal_record(&valid).is_ok());

    let StoredRecord::TaskAcceptance(value) = &mut acceptance else {
        unreachable!();
    };
    value.conclusions.swap(0, 1);
    reject_rule(acceptance);

    let mut requirement = seal_record(&example(REQUIREMENT_ACCEPTANCE_SCHEMA))
        .unwrap()
        .record;
    let StoredRecord::RequirementAcceptance(value) = &mut requirement else {
        unreachable!();
    };
    value.conclusions[0].correction_refs.push(RecordRef {
        kind: RecordKind::Correction,
        id: RecordId::parse("cor-1").unwrap(),
        version: 2,
    });
    reject_rule(requirement.clone());

    let StoredRecord::RequirementAcceptance(value) = &mut requirement else {
        unreachable!();
    };
    value.conclusions[0].correction_refs[0].version = 1;
    value.conclusions[0].task_refs.push(RecordRef {
        kind: RecordKind::Task,
        id: RecordId::parse("task-1").unwrap(),
        version: 0,
    });
    reject_rule(requirement.clone());

    let StoredRecord::RequirementAcceptance(value) = &mut requirement else {
        unreachable!();
    };
    value.conclusions[0].task_refs[0].version = 1;
    let valid = encode(&RecordEnvelope {
        digest: "old".to_owned(),
        record: requirement,
    })
    .unwrap();
    assert!(validate_record(&valid).valid);
    assert!(seal_record(&valid).is_ok());
}

#[test]
fn discussion_question_options_require_objects_but_remain_optional() {
    let discussion = DISCUSSION.replace(r#""version":1"#, r#""version":2"#);
    let valid = discussion.replace(
        r#""questions":[]"#,
        r#""questions":[{"id":"q1","text":"Format?","options":[{"id":"1","text":"PDF"}]}]"#,
    );
    assert_ne!(discussion, valid);
    assert!(validate_record(&valid).valid);
    assert!(seal_record(&valid).is_ok());

    let omitted = valid.replace(r#","options":[{"id":"1","text":"PDF"}]"#, "");
    assert_ne!(valid, omitted);
    assert!(validate_record(&omitted).valid);

    let invalid = valid.replace(
        r#""options":[{"id":"1","text":"PDF"}]"#,
        r#""options":[["1","PDF"]]"#,
    );
    assert_ne!(valid, invalid);
    reject(
        &invalid,
        RecordErrorCode::InvalidType,
        Some("/record/questions/0/options/0"),
    );
}

#[test]
fn tagged_enum_diagnostics_never_mistake_the_parent_for_an_inner_key() {
    let input = example(REQUIREMENT_ACCEPTANCE_SCHEMA);
    let original = r#""scope":{"kind":"discussion"}"#;
    assert!(input.contains(original));

    for (replacement, code, actual_path) in [
        (
            r#""scope":{"kind":"requirement","requirement_id":"R01","scope":"private-value"}"#,
            RecordErrorCode::UnknownField,
            "/record/conclusions/0/scope/scope",
        ),
        (
            r#""scope":{"kind":"requirement"}"#,
            RecordErrorCode::MissingField,
            "/record/conclusions/0/scope/requirement_id",
        ),
        (
            r#""scope":{"kind":"requirement","requirement_id":"R01","requirement_id":"R02"}"#,
            RecordErrorCode::DuplicateField,
            "/record/conclusions/0/scope/requirement_id",
        ),
        (
            r#""scope":{"kind":"private-value"}"#,
            RecordErrorCode::InvalidType,
            "/record/conclusions/0/scope/kind",
        ),
        (
            r#""scope":{"requirement_id":"R01"}"#,
            RecordErrorCode::MissingField,
            "/record/conclusions/0/scope/kind",
        ),
    ] {
        let invalid = input.replace(original, replacement);
        let result = validate_record(&invalid);
        assert!(!result.valid);
        assert_eq!(result.digest_status, DigestStatus::NotChecked);
        let error = result.error.unwrap();
        assert_eq!(error.code, code, "{error:?}");
        assert!(
            error.path.as_deref().is_none_or(|path| path == actual_path),
            "{error:?}"
        );
        assert!(!error.message.contains("private-value"));
        assert_eq!(seal_record(&invalid).unwrap_err(), error);
    }
    // A normal, non-buffered struct still reports an actual unknown key.
    let correction = example(CORRECTION_SCHEMA)
        .replace(r#""target":{"#, r#""target":{"target":"private-value","#);
    reject(
        &correction,
        RecordErrorCode::UnknownField,
        Some("/record/target/target"),
    );
}

#[test]
fn evidence_ref_errors_point_to_the_actual_child_field() {
    for (evidence, code, child) in [
        (
            r#"{"kind":"request","id":"R01","extra":false}"#,
            RecordErrorCode::UnknownField,
            "extra",
        ),
        (
            r#"{"kind":"request","id":"R01","id":"R02"}"#,
            RecordErrorCode::DuplicateField,
            "id",
        ),
        (r#"{"kind":"request"}"#, RecordErrorCode::MissingField, "id"),
        (
            r#"{"kind":"unknown","id":"R01"}"#,
            RecordErrorCode::InvalidType,
            "kind",
        ),
    ] {
        let input = DISCUSSION.replace(
            r#""round_evidence":[]"#,
            &format!(
                r#""round_evidence":[{{"target":{{"kind":"goal"}},"confirmed_by":[{evidence}]}}]"#
            ),
        );
        let path = format!("/record/round_evidence/0/confirmed_by/0/{child}");
        reject(&input, code, Some(&path));
    }
}
