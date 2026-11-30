//! Shared pure integrity and approval digest computations.

use sha2::{Digest, Sha256};
use work_model::{TASK_PREVIEW_FILE_SCHEMA, TaskPreview, WorkError};

use crate::encode;

/// Digest of arbitrary bytes as lowercase hex text.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Approval identity is separate from the formal record integrity digest.
/// The schema/domain and typed canonical payload include the independent ID.
pub fn approval_digest(preview: &TaskPreview) -> Result<String, WorkError> {
    let canonical = format!("{TASK_PREVIEW_FILE_SCHEMA}\\0{}", encode(preview)?);
    Ok(digest(canonical.as_bytes()))
}

#[cfg(test)]
mod tests;
