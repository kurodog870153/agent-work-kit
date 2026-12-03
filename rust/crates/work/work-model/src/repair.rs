//! Current-record repair results; not a publication or approval.

use serde::Serialize;

pub const RECORD_REPAIR_REQUEST: &str = "work-record-repair-request";
pub const RECORD_VALIDATE_RESPONSE: &str = "work-record-validate-response";
pub const RECORD_SEAL_RESPONSE: &str = "work-record-seal-response";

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
pub struct RecordDiagnostic {
    pub code: RecordErrorCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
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
pub struct RecordValidation {
    pub valid: bool,
    pub digest_status: DigestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RecordDiagnostic>,
}
