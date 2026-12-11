//! Store-independent current record validation and sealing.

use work_model::{RecordDiagnostic, RecordEnvelope, RecordValidation, StoredRecord};

pub fn validate_record(text: &str) -> RecordValidation {
    work_operations::validate_record(text)
}

pub fn seal_record(text: &str) -> Result<RecordEnvelope<StoredRecord>, RecordDiagnostic> {
    work_operations::seal_record(text)
}
