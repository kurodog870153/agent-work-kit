//! Domain-owned contract IDs and schemas generated from their Rust models.

use crate::*;
use contract_core::{
    ContractResult,
    model::{ContractKind, ContractRecord},
};

pub const DOMAIN: &str = "work";

/// The repair contract describes the existing raw repair input without replacing
/// its duplicate-key, object-shape or digest diagnostics.
#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RecordRepairInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
    record: StoredRecord,
}

pub(crate) fn schema_task_preview_envelope(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_PREVIEW_FILE_SCHEMA)
}

pub(crate) fn schema_task_preview_save_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_PREVIEW_SAVE_SCHEMA)
}

pub(crate) fn schema_task_preview_apply_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_PREVIEW_APPLY_SCHEMA)
}

pub(crate) fn schema_task_preview_save_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_PREVIEW_SAVE_RESPONSE)
}

pub(crate) fn schema_task_preview_apply_data(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_PREVIEW_APPLY_RESPONSE)
}

pub(crate) fn schema_discussion_record(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(DISCUSSION_SCHEMA)
}

pub(crate) fn schema_correction_record(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(CORRECTION_SCHEMA)
}

pub(crate) fn schema_discussion_create_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(DISCUSSION_CREATE_SCHEMA)
}

pub(crate) fn schema_discussion_round_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(DISCUSSION_ROUND_SCHEMA)
}

pub(crate) fn schema_correction_draft_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(DRAFT_REQUEST_SCHEMA)
}

pub(crate) fn schema_correction_apply_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(APPLY_REQUEST_SCHEMA)
}

pub(crate) fn schema_write_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(WRITE_RESPONSE)
}

pub(crate) fn schema_status_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(STATUS_RESPONSE)
}

pub(crate) fn schema_correction_preview_data(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(CORRECTION_PREVIEW_RESPONSE)
}

pub(crate) fn schema_task_record(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_SCHEMA)
}

pub(crate) fn schema_execution_record(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(EXECUTION_SCHEMA)
}

pub(crate) fn schema_task_acceptance_record(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_ACCEPTANCE_SCHEMA)
}

pub(crate) fn schema_requirement_acceptance_record(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(REQUIREMENT_ACCEPTANCE_SCHEMA)
}

pub(crate) fn schema_task_create_request(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_CREATE_SCHEMA)
}

pub(crate) fn schema_task_revise_request(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_REVISE_SCHEMA)
}

pub(crate) fn schema_task_retire_request(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_RETIRE_SCHEMA)
}

pub(crate) fn schema_task_complete_request(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_COMPLETE_SCHEMA)
}

pub(crate) fn schema_execution_record_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(EXECUTION_RECORD_SCHEMA)
}

pub(crate) fn schema_task_acceptance_record_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_ACCEPTANCE_RECORD_SCHEMA)
}

pub(crate) fn schema_requirement_acceptance_record_request(
    _: &mut schemars::SchemaGenerator,
) -> schemars::Schema {
    contract_core::schema::string_constant(REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA)
}

/// Generate every current public contract from its actual model.
pub fn contract_records() -> ContractResult<Vec<ContractRecord>> {
    Ok(vec![
        ContractRecord::for_type::<RecordRepairInput>(
            RECORD_REPAIR_REQUEST,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<RecordValidation>(
            RECORD_VALIDATE_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<RecordEnvelope<StoredRecord>>(
            RECORD_SEAL_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<contract_core::schema::ErrorEnvelope<ErrorData>>(
            "work-error-response",
            ContractKind::Envelope,
        )?,
        ContractRecord::for_type::<DiscussionCreateRequest>(
            DISCUSSION_CREATE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<DiscussionRoundRequest>(
            DISCUSSION_ROUND_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<CorrectionDraftRequest>(
            DRAFT_REQUEST_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<CorrectionApplyRequest>(
            APPLY_REQUEST_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<WriteData>(WRITE_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<StatusData>(STATUS_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<CorrectionPreviewData>(
            CORRECTION_PREVIEW_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<TaskCreateRequest>(
            TASK_CREATE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskReviseRequest>(
            TASK_REVISE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskRetireRequest>(
            TASK_RETIRE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskPreviewSaveRequest>(
            TASK_PREVIEW_SAVE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskPreviewApplyRequest>(
            TASK_PREVIEW_APPLY_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskPreviewSaveData>(
            TASK_PREVIEW_SAVE_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<TaskPreviewApplyData>(
            TASK_PREVIEW_APPLY_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<TaskCompleteRequest>(
            TASK_COMPLETE_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<ExecutionRecordRequest>(
            EXECUTION_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<TaskAcceptanceRecordRequest>(
            TASK_ACCEPTANCE_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<RequirementAcceptanceRecordRequest>(
            REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
        )?,
        ContractRecord::for_type::<RecordEnvelope<DiscussionRecord>>(
            DISCUSSION_SCHEMA,
            ContractKind::Artifact,
        )?,
        ContractRecord::for_type::<RecordEnvelope<CorrectionRecord>>(
            CORRECTION_SCHEMA,
            ContractKind::Artifact,
        )?,
        ContractRecord::for_type::<RecordEnvelope<TaskRecord>>(
            TASK_SCHEMA,
            ContractKind::Artifact,
        )?,
        ContractRecord::for_type::<RecordEnvelope<ExecutionRecord>>(
            EXECUTION_SCHEMA,
            ContractKind::Artifact,
        )?,
        ContractRecord::for_type::<RecordEnvelope<TaskAcceptanceRecord>>(
            TASK_ACCEPTANCE_SCHEMA,
            ContractKind::Artifact,
        )?,
        ContractRecord::for_type::<RecordEnvelope<RequirementAcceptanceRecord>>(
            REQUIREMENT_ACCEPTANCE_SCHEMA,
            ContractKind::Artifact,
        )?,
    ])
}

impl contract_core::schema::ContractSchema for CorrectionApplyRequest {}
impl contract_core::schema::ContractSchema for CorrectionDraftRequest {}
impl contract_core::schema::ContractSchema for CorrectionPreviewData {}
impl contract_core::schema::ContractSchema for DiscussionCreateRequest {}
impl contract_core::schema::ContractSchema for DiscussionRoundRequest {}
impl contract_core::schema::ContractSchema for ExecutionRecordRequest {}
impl contract_core::schema::ContractSchema for RecordRepairInput {}
impl contract_core::schema::ContractSchema for RecordValidation {}
impl contract_core::schema::ContractSchema for RequirementAcceptanceRecordRequest {}
impl contract_core::schema::ContractSchema for StatusData {}
impl contract_core::schema::ContractSchema for TaskAcceptanceRecordRequest {}
impl contract_core::schema::ContractSchema for TaskPreviewApplyData {}
impl contract_core::schema::ContractSchema for TaskPreviewApplyRequest {}
impl contract_core::schema::ContractSchema for TaskCompleteRequest {}
impl contract_core::schema::ContractSchema for TaskCreateRequest {}
impl contract_core::schema::ContractSchema for TaskPreviewSaveData {}
impl contract_core::schema::ContractSchema for TaskPreviewSaveRequest {}
impl contract_core::schema::ContractSchema for TaskRetireRequest {}
impl contract_core::schema::ContractSchema for TaskReviseRequest {}
impl contract_core::schema::ContractSchema for WriteData {}
