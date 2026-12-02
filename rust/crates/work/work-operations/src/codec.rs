//! Typed text encoding of stored records. The text form is the formal record;
//! callers keep the encoded text verbatim and never re-normalise it.

use serde::Serialize;
use serde::de::DeserializeOwned;
use work_model::{Reason, RecordEnvelope, WorkError};

/// Encode one record as canonical pretty text ending in a newline.
pub fn encode<T: Serialize>(record: &T) -> Result<String, WorkError> {
    let mut text = serde_json::to_string_pretty(record)
        .map_err(|error| WorkError::new(Reason::InvalidRecord, error.to_string()))?;
    text.push('\n');
    Ok(text)
}

/// Decode a stored record, rejecting unknown fields and malformed text.
pub fn decode<T: DeserializeOwned>(text: &str) -> Result<T, WorkError> {
    serde_json::from_str(text)
        .map_err(|error| WorkError::new(Reason::InvalidRecord, error.to_string()))
}

/// Compute the integrity digest of canonical stored record text.
pub fn record_digest<T: Serialize>(record: &T) -> Result<String, WorkError> {
    Ok(crate::digest(encode(record)?.as_bytes()))
}

/// Encode a complete formal envelope, without publication or approval.
pub fn seal<T: Serialize>(record: &T) -> Result<String, WorkError> {
    encode(&RecordEnvelope {
        digest: record_digest(record)?,
        record,
    })
}

/// Strictly verify the formal envelope before exposing the record.
pub fn unseal<T: Serialize + DeserializeOwned>(text: &str) -> Result<T, WorkError> {
    let envelope: RecordEnvelope<T> = decode(text)?;
    if record_digest(&envelope.record)? != envelope.digest {
        return Err(WorkError::new(
            Reason::InvalidRecord,
            "record content does not match its stored digest",
        ));
    }
    Ok(envelope.record)
}

#[cfg(test)]
mod tests;
