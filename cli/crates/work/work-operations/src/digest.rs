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

/// A persisted Preview generation is part of the approval identity. Keep the
/// generation visible so distinct generations cannot share the same token.
pub fn preview_generation_digest(
    preview: &TaskPreview,
    generation: u64,
) -> Result<String, WorkError> {
    let canonical = format!(
        "{TASK_PREVIEW_FILE_SCHEMA}\\0{generation}\\0{}",
        encode(preview)?
    );
    Ok(format!("{generation}:{}", digest(canonical.as_bytes())))
}

pub fn preview_digest_matches(preview: &TaskPreview, stored: &str) -> Result<bool, WorkError> {
    if let Some((generation, _)) = stored.split_once(':') {
        let Ok(generation) = generation.parse::<u64>() else {
            return Ok(false);
        };
        return Ok(generation != 0 && preview_generation_digest(preview, generation)? == stored);
    }
    Ok(approval_digest(preview)? == stored)
}

#[cfg(test)]
mod tests;
