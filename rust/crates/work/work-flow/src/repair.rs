//! Delegate the record repair use cases without assembling a store.

use work_model::{RecordDiagnostic, RecordEnvelope, RecordValidation, StoredRecord};

pub fn record_validate(text: &str) -> RecordValidation {
    work_feature::validate_record(text)
}

pub fn record_seal(text: &str) -> Result<RecordEnvelope<StoredRecord>, RecordDiagnostic> {
    work_feature::seal_record(text)
}
