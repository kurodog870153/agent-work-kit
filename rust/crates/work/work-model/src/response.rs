//! Typed response shapes of the Work CLI.

use serde::Serialize;

use crate::{RecordId, RecordKind};

/// Public CLI success and failure envelope.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Envelope<T> {
    Ok { data: T },
    Error { error: ErrorData },
}

/// Public error fields; the CLI owns conversion from domain and contract errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ErrorData {
    #[serde(flatten)]
    pub common: contract_core::schema::ErrorFields,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Box<contract_core::error::Diagnostic>>,
}

impl contract_core::schema::ContractSchema for ErrorData {}

pub const WRITE_RESPONSE: &str = "work-write-response";
pub const STATUS_RESPONSE: &str = "work-status-response";
pub const CORRECTION_PREVIEW_RESPONSE: &str = "work-correction-preview-response";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct WriteData {
    #[schemars(schema_with = "crate::description::schema_write_data")]
    /// Current contract identifier; use the declared constant.
    pub schema: &'static str,
    pub kind: RecordKind,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct StatusData {
    #[schemars(schema_with = "crate::description::schema_status_data")]
    /// Current contract identifier; use the declared constant.
    pub schema: &'static str,
    #[serde(flatten)]
    pub records: std::collections::BTreeMap<RecordKind, crate::RecordStatistics>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct CorrectionPreviewData {
    #[schemars(schema_with = "crate::description::schema_correction_preview_data")]
    /// Current contract identifier; use the declared constant.
    pub schema: &'static str,
    pub candidate: String,
    #[schemars(range(min = 1))]
    /// Use the version returned by Correction Preview.
    pub reviewed_target_version: u32,
}
