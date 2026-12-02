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
    require("statement", &request.statement)?;
    require("reason", &request.reason)?;
    if request.target.kind == RecordKind::Correction {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "a Correction cannot target another Correction",
        ));
    }
    if request.target.version == 0 {
        return Err(WorkError::new(
            Reason::InvalidRequest,
            "target version starts at 1",
        ));
    }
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

#[cfg(test)]
mod tests;
