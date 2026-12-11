//! Rules for additive Correction records.

use work_model::{
    CORRECTION_SCHEMA, CorrectionDraftRequest, CorrectionRecord, Reason, RecordKind, RequiredText,
    WorkError,
};

fn require(field: &'static str, value: &str) -> Result<(), WorkError> {
    RequiredText::parse(field, value)
        .map(|_| ())
        .map_err(WorkError::from)
}

/// Build a Correction. Corrections are additive and never target themselves.
pub fn new_correction(request: CorrectionDraftRequest) -> Result<CorrectionRecord, WorkError> {
    check_correction(&request.target, &request.statement, &request.reason)?;
    Ok(CorrectionRecord {
        schema: CORRECTION_SCHEMA.to_owned(),
        id: request.id,
        version: 1,
        target: request.target,
        statement: request.statement,
        reason: request.reason,
        origin: request.origin,
    })
}

pub(crate) fn check_correction(
    target: &work_model::RecordRef,
    statement: &str,
    reason: &str,
) -> Result<(), WorkError> {
    require("statement", statement)?;
    require("reason", reason)?;
    if target.kind == RecordKind::Correction {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "a Correction cannot target another Correction",
        ));
    }
    if target.version == 0 {
        return Err(WorkError::new(
            Reason::InvalidRequest,
            "target version starts at 1",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
