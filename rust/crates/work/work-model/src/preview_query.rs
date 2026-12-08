//! Non-persistent Preview query shapes; storage and approval bytes stay unchanged.

use contract_core::schema::{ContractSchema, SchemaDocument};
use schemars::JsonSchema;
use serde::{Serialize, Serializer, ser::SerializeSeq};

use crate::*;

pub const TASK_PREVIEW_GET_RESPONSE: &str = "work-task-preview-get-response";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
/// Formal record implicated in a preview conflict.
pub struct ConflictRecord {
    pub kind: RecordKind,
    pub id: RecordId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
/// Business condition that would prevent application of the reviewed preview.
pub struct PreviewConflict {
    pub reason: Reason,
    /// Formal records involved in the conflict.
    pub records: Vec<ConflictRecord>,
}

/// Legal stored TASK Field Paths; never includes original or replacement values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum TaskChangedField {
    #[serde(rename = "specification.title")]
    Title,
    #[serde(rename = "specification.goal")]
    Goal,
    #[serde(rename = "specification.discussion_refs")]
    DiscussionRefs,
    #[serde(rename = "specification.deliverables")]
    Deliverables,
    #[serde(rename = "specification.constraints")]
    Constraints,
    #[serde(rename = "specification.decisions")]
    Decisions,
    #[serde(rename = "specification.dependencies")]
    Dependencies,
    #[serde(rename = "specification.criteria")]
    Criteria,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "revision")]
    Revision,
    #[serde(rename = "retirement")]
    Retirement,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
/// Fields that would change on one task if the preview were applied.
pub struct PreviewChange {
    pub task_id: RecordId,
    /// Stored task field paths changed by the candidate.
    pub fields: Vec<TaskChangedField>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
/// Preflight conflict and changes computed when reading the preview.
pub struct PreviewDerived {
    /// First Apply preflight business conflict, or null. Technical errors propagate.
    pub conflict: Option<PreviewConflict>,
    /// Changes compared with the exact before version.
    pub changes: Vec<PreviewChange>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
/// Saved preview with optional latest-state preflight information.
pub struct TaskPreviewQueryRecord {
    pub id: RecordId,
    #[serde(flatten)]
    pub envelope: TaskPreviewEnvelope,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Preflight information when explicitly requested.
    pub derived: Option<PreviewDerived>,
}

impl ContractSchema for TaskPreviewQueryRecord {}

#[derive(Debug, Clone)]
pub struct TaskPreviewGetRequest {
    pub ids: QueryIds,
    pub projection: FieldProjection,
}

impl TaskPreviewGetRequest {
    pub fn parse(ids: &str, fields: &str) -> Result<Self, WorkError> {
        let schema = preview_query_schema()?;
        let projection =
            FieldProjection::parse_root(&schema, fields, &["id", "digest"], &["derived"])
                .map_err(query_error)?;
        Ok(Self {
            ids: QueryIds::parse(ids)?,
            projection,
        })
    }
}

pub struct TaskPreviewGetData {
    pub records: Vec<TaskPreviewQueryRecord>,
    pub projection: FieldProjection,
}

impl Serialize for TaskPreviewGetData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut array = serializer.serialize_seq(Some(self.records.len()))?;
        for record in &self.records {
            array.serialize_element(&self.projection.project(record))?;
        }
        array.end()
    }
}

pub fn preview_query_schema() -> Result<SchemaDocument, WorkError> {
    SchemaDocument::for_type::<TaskPreviewQueryRecord>().map_err(query_error)
}

pub fn preview_query_contracts()
-> contract_core::ContractResult<Vec<contract_core::model::ContractRecord>> {
    Ok(vec![
        contract_core::model::ContractRecord::for_projected_array::<TaskPreviewQueryRecord>(
            TASK_PREVIEW_GET_RESPONSE,
            &["id", "digest"],
        )?,
    ])
}
