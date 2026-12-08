//! Current-record repair results; not a publication or approval.

use serde::{Deserialize, Deserializer, Serialize};

use crate::{RecordEnvelope, StoredRecord};

pub const RECORD_REPAIR_REQUEST: &str = "work-record-repair-request";
pub const RECORD_VALIDATE_RESPONSE: &str = "work-record-validate-response";

/// Offline repair input with an optional integrity digest and a formal record.
#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordRepairInput<T> {
    #[serde(
        default,
        deserialize_with = "optional_digest",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(default, with = "String")]
    /// Existing integrity digest if available, supplied as a non-null string.
    pub digest: Option<String>,
    pub record: T,
}

fn optional_digest<'de, D: Deserializer<'de>>(decoder: D) -> Result<Option<String>, D::Error> {
    String::deserialize(decoder).map(Some)
}

impl RecordEnvelope<StoredRecord> {
    /// Artifact contract for this sealed envelope.
    pub fn artifact_id(&self) -> &str {
        self.record.schema()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DigestStatus {
    Valid,
    Mismatch,
    Missing,
    NotChecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordErrorCode {
    InvalidJson,
    MissingField,
    UnknownField,
    DuplicateField,
    InvalidType,
    UnsupportedSchema,
    RuleViolation,
    InvalidRecord,
}

impl RecordErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidJson => "invalid_json",
            Self::MissingField => "missing_field",
            Self::UnknownField => "unknown_field",
            Self::DuplicateField => "duplicate_field",
            Self::InvalidType => "invalid_type",
            Self::UnsupportedSchema => "unsupported_schema",
            Self::RuleViolation => "rule_violation",
            Self::InvalidRecord => "invalid_record",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Reason and location of a rejected repair record.
pub struct RecordDiagnostic {
    /// Stable identifier for the failed record validation rule.
    pub code: RecordErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Property path where the failure was found.
    pub path: Option<String>,
    /// Explanation of the validation failure.
    pub message: String,
}

impl RecordDiagnostic {
    pub fn new(code: RecordErrorCode, path: Option<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            path,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Single-record validation report for offline repair.
pub struct RecordValidation {
    /// Whether this single record passed current record validation.
    pub valid: bool,
    /// Whether the digest was missing, matched, or differed.
    pub digest_status: DigestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Failure detail when the supplied record is invalid.
    pub error: Option<RecordDiagnostic>,
}
