//! Domain-owned contract IDs and schemas generated from their Rust models.

use crate::*;
use contract_core::{
    ContractResult,
    model::{ContractKind, ContractRecord},
};

pub const DOMAIN: &str = "work";
pub const ERROR_RESPONSE: &str = "work-error-response";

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

pub(crate) fn schema_task_keep_request(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(TASK_KEEP_SCHEMA)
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

impl contract_core::model::PublicContract for TaskPreviewEnvelope {
    const ID: &'static str = TASK_PREVIEW_FILE_SCHEMA;
    const KIND: ContractKind = ContractKind::Artifact;
}

impl contract_core::model::PublicContract for RecordRepairInput<StoredRecord> {
    const ID: &'static str = RECORD_REPAIR_REQUEST;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for RecordValidation {
    const ID: &'static str = RECORD_VALIDATE_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for ErrorData {
    const ID: &'static str = ERROR_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for DiscussionCreateRequest {
    const ID: &'static str = DISCUSSION_CREATE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for DiscussionRoundRequest {
    const ID: &'static str = DISCUSSION_ROUND_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for CorrectionDraftRequest {
    const ID: &'static str = DRAFT_REQUEST_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for CorrectionApplyRequest {
    const ID: &'static str = APPLY_REQUEST_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for WriteData {
    const ID: &'static str = WRITE_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for StatusData {
    const ID: &'static str = STATUS_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for CorrectionPreviewData {
    const ID: &'static str = CORRECTION_PREVIEW_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for TaskCreateRequest {
    const ID: &'static str = TASK_CREATE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskReviseRequest {
    const ID: &'static str = TASK_REVISE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskRetireRequest {
    const ID: &'static str = TASK_RETIRE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskKeepRequest {
    const ID: &'static str = TASK_KEEP_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskPreviewSaveRequest {
    const ID: &'static str = TASK_PREVIEW_SAVE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskPreviewApplyRequest {
    const ID: &'static str = TASK_PREVIEW_APPLY_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskPreviewSaveData {
    const ID: &'static str = TASK_PREVIEW_SAVE_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for TaskPreviewApplyData {
    const ID: &'static str = TASK_PREVIEW_APPLY_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for TaskCompleteRequest {
    const ID: &'static str = TASK_COMPLETE_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for ExecutionRecordRequest {
    const ID: &'static str = EXECUTION_RECORD_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for TaskAcceptanceRecordRequest {
    const ID: &'static str = TASK_ACCEPTANCE_RECORD_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for RequirementAcceptanceRecordRequest {
    const ID: &'static str = REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

/// Contracts exposed through nested draft requests and persisted artifacts.
pub fn artifact_and_draft_contracts() -> ContractResult<Vec<ContractRecord>> {
    use contract_core::model::PublicContract;
    let mut contracts = StoredRecordSchema::contracts()?;
    contracts.push(TaskPreviewEnvelope::contract()?);
    contracts.extend(TaskDraft::request_contracts()?);
    Ok(contracts)
}

impl contract_core::schema::ContractSchema for TaskPreviewEnvelope {}
impl contract_core::schema::ContractSchema for CorrectionApplyRequest {}
impl contract_core::schema::ContractSchema for CorrectionDraftRequest {}
impl contract_core::schema::ContractSchema for CorrectionPreviewData {}
impl contract_core::schema::ContractSchema for DiscussionCreateRequest {}
impl contract_core::schema::ContractSchema for DiscussionRoundRequest {}
impl contract_core::schema::ContractSchema for ExecutionRecordRequest {}
impl contract_core::schema::ContractSchema for RecordRepairInput<StoredRecord> {}
impl contract_core::schema::ContractSchema for RecordValidation {}
impl contract_core::schema::ContractSchema for RequirementAcceptanceRecordRequest {}
impl contract_core::schema::ContractSchema for StatusData {}
impl contract_core::schema::ContractSchema for TaskAcceptanceRecordRequest {}
impl contract_core::schema::ContractSchema for TaskPreviewApplyData {}
impl contract_core::schema::ContractSchema for TaskPreviewApplyRequest {}
impl contract_core::schema::ContractSchema for TaskCompleteRequest {}
impl contract_core::schema::ContractSchema for TaskCreateRequest {}
impl contract_core::schema::ContractSchema for TaskKeepRequest {}
impl contract_core::schema::ContractSchema for TaskPreviewSaveData {}
impl contract_core::schema::ContractSchema for TaskPreviewSaveRequest {}
impl contract_core::schema::ContractSchema for TaskRetireRequest {}
impl contract_core::schema::ContractSchema for TaskReviseRequest {}
impl contract_core::schema::ContractSchema for WriteData {}
