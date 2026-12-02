use super::*;
use work_model::{Origin, OriginSource, RecordId, RecordRef};

fn origin() -> Origin {
    Origin {
        source: OriginSource::User,
        reference: None,
    }
}

fn draft(kind: RecordKind, version: u32, statement: &str) -> CorrectionDraftRequest {
    CorrectionDraftRequest {
        schema: String::new(),
        id: RecordId::parse("cor-1").unwrap(),
        target: RecordRef {
            kind,
            id: RecordId::parse("disc-1").unwrap(),
            version,
        },
        statement: statement.to_owned(),
        reason: "typo".to_owned(),
        origin: origin(),
    }
}

#[test]
fn correction_rules_reject_self_targeting_and_blank_text() {
    assert!(new_correction(draft(RecordKind::Discussion, 1, "fixed")).is_ok());
    assert_eq!(
        new_correction(draft(RecordKind::Correction, 1, "x"))
            .unwrap_err()
            .reason,
        Reason::RuleViolation
    );
    assert!(new_correction(draft(RecordKind::Discussion, 0, "x")).is_err());
    assert!(new_correction(draft(RecordKind::Discussion, 1, " ")).is_err());
}
