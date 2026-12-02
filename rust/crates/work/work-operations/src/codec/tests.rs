use super::*;
use work_model::{
    CurrentState, DISCUSSION_SCHEMA, DiscussionRecord, DiscussionStatus, RecordId, RequirementInput,
};

fn record() -> DiscussionRecord {
    DiscussionRecord {
        schema: DISCUSSION_SCHEMA.to_owned(),
        id: RecordId::parse("src-1").unwrap(),
        version: 1,
        status: DiscussionStatus::Open,
        requests: vec![RequirementInput {
            id: "request-1".to_owned(),
            text: "a\r\n  b\t".to_owned(),
        }],
        current_state: CurrentState::default(),
        open_request_ids: vec!["request-1".to_owned()],
        questions: Vec::new(),
        pending: Vec::new(),
        round_evidence: Vec::new(),
    }
}

#[test]
fn encoding_round_trips_without_changing_bytes() {
    let text = encode(&record()).unwrap();
    assert!(text.ends_with('\n'));
    let decoded: DiscussionRecord = decode(&text).unwrap();
    assert_eq!(decoded, record());
    assert_eq!(encode(&decoded).unwrap(), text);
}

#[test]
fn unknown_fields_and_malformed_text_are_rejected() {
    let text = encode(&record())
        .unwrap()
        .replace("\"requests\"", "\"extra\": 1, \"requests\"");
    assert_eq!(
        decode::<DiscussionRecord>(&text).unwrap_err().reason,
        Reason::InvalidRecord
    );
    assert!(decode::<DiscussionRecord>("{").is_err());
}
