//! Non-persistent Preview query shapes; storage and approval bytes stay unchanged.

use std::collections::BTreeMap;

use contract_core::schema::{ContractSchema, SchemaDocument};
use contract_core::selection::{CollectionContract, CollectionSelection};
use schemars::JsonSchema;
use serde::{Serialize, Serializer, ser::SerializeSeq};

use crate::*;

pub const TASK_PREVIEW_GET_RESPONSE: &str = "work-task-preview-get-response";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ConflictRecord {
    pub kind: RecordKind,
    pub id: RecordId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PreviewConflict {
    pub reason: Reason,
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
pub struct PreviewChange {
    pub task_id: RecordId,
    pub fields: Vec<TaskChangedField>,
}

#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct PreviewDerived {
    /// First Apply preflight business conflict, or null. Technical errors propagate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<Option<PreviewConflict>>,
    /// Select by task_id; last is not supported. Compared with the exact before version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<PreviewChange>>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskPreviewQueryRecord {
    pub id: RecordId,
    #[serde(flatten)]
    pub envelope: TaskPreviewEnvelope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derived: Option<PreviewDerived>,
}

impl ContractSchema for TaskPreviewQueryRecord {}

impl TaskPreviewQueryRecord {
    pub fn select(&mut self, selections: &BTreeMap<String, CollectionSelection>) {
        self.apply_selections(selections);
    }
}

pub fn preview_field_catalog() -> Result<FieldCatalog, WorkError> {
    Ok(FieldCatalog {
        fields: preview_query_schema()?.fields().map_err(query_error)?,
    })
}

impl CollectionContract for TaskPreviewQueryRecord {
    fn collection_rules() -> &'static [contract_core::selection::CollectionRule<'static>] {
        use contract_core::selection::CollectionRule;
        &[
            CollectionRule {
                path: "preview.discussion_refs",
                identity: "id",
                ordered: false,
            },
            CollectionRule {
                path: "preview.tasks",
                identity: "candidate.id",
                ordered: false,
            },
            CollectionRule {
                path: "preview.tasks",
                identity: "task_ref.id",
                ordered: false,
            },
            CollectionRule {
                path: "derived.changes",
                identity: "task_id",
                ordered: false,
            },
        ]
    }
    fn apply_selections(&mut self, selections: &BTreeMap<String, CollectionSelection>) {
        self.envelope.apply_selections(selections);
        if let Some(changes) = self.derived.as_mut().and_then(|d| d.changes.as_mut())
            && let Some(selection) = selections.get("derived.changes")
        {
            selection.retain(changes, |item| Some(item.task_id.as_str()));
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaskPreviewGetRequest {
    pub ids: QueryIds,
    pub projection: FieldProjection,
    pub selections: BTreeMap<String, CollectionSelection>,
}

impl TaskPreviewGetRequest {
    pub fn parse(ids: &str, fields: &str, selectors: &[String]) -> Result<Self, WorkError> {
        let schema = preview_query_schema()?;
        let projection = FieldProjection::parse(&schema, fields, &["id", "digest"], &["derived"])
            .map_err(query_error)?;
        let selections = contract_core::selection::parse(
            selectors,
            TaskPreviewQueryRecord::collection_rules(),
            &projection,
        )
        .map_err(query_error)?;
        Ok(Self {
            ids: QueryIds::parse(ids)?,
            projection,
            selections,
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
