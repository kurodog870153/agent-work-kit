//! Fixed formal record variants shared by validation and storage.

use serde::Serialize;

use crate::{
    CollectionScope, CorrectionRecord, DiscussionRecord, ExecutionRecord, RecordId, RecordKind,
    RecordRef, RequirementAcceptanceRecord, TaskAcceptanceRecord, TaskRecord,
};

/// One published version of a record, typed by kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum StoredRecord {
    Discussion(DiscussionRecord),
    Correction(CorrectionRecord),
    Task(TaskRecord),
    Execution(ExecutionRecord),
    TaskAcceptance(TaskAcceptanceRecord),
    RequirementAcceptance(RequirementAcceptanceRecord),
}

macro_rules! each_record {
    ($value:expr, $record:ident => $body:expr) => {
        match $value {
            StoredRecord::Discussion($record) => $body,
            StoredRecord::Correction($record) => $body,
            StoredRecord::Task($record) => $body,
            StoredRecord::Execution($record) => $body,
            StoredRecord::TaskAcceptance($record) => $body,
            StoredRecord::RequirementAcceptance($record) => $body,
        }
    };
}

impl StoredRecord {
    pub fn kind(&self) -> RecordKind {
        match self {
            Self::Discussion(_) => RecordKind::Discussion,
            Self::Correction(_) => RecordKind::Correction,
            Self::Task(_) => RecordKind::Task,
            Self::Execution(_) => RecordKind::Execution,
            Self::TaskAcceptance(_) => RecordKind::TaskAcceptance,
            Self::RequirementAcceptance(_) => RecordKind::RequirementAcceptance,
        }
    }

    pub fn id(&self) -> &RecordId {
        each_record!(self, record => &record.id)
    }

    pub fn version(&self) -> u32 {
        each_record!(self, record => record.version)
    }

    pub fn schema(&self) -> &str {
        each_record!(self, record => &record.schema)
    }

    /// Match only the structured association selected by the feature.
    pub fn belongs_to(&self, scope: &CollectionScope) -> bool {
        match (self, scope) {
            (Self::Task(record), CollectionScope::TasksForDiscussion { discussion_id }) => {
                record.references_discussion(discussion_id)
            }
            (Self::Task(record), CollectionScope::TasksDependingOnTask { task_id }) => {
                record.specification.dependencies.contains(task_id)
            }
            (Self::Execution(record), CollectionScope::ExecutionsForTask { task_id }) => {
                &record.task_id == task_id
            }
            (Self::TaskAcceptance(record), CollectionScope::TaskAcceptanceForTask { task_id }) => {
                &record.task_id == task_id
            }
            (
                Self::RequirementAcceptance(record),
                CollectionScope::RequirementAcceptanceForDiscussion { discussion_id },
            ) => &record.discussion_id == discussion_id,
            (
                Self::Correction(record),
                CollectionScope::CorrectionsForRecord {
                    target_kind,
                    target_id,
                },
            ) => record.target.kind == *target_kind && &record.target.id == target_id,
            _ => false,
        }
    }

    pub fn reference(&self) -> RecordRef {
        RecordRef {
            kind: self.kind(),
            id: self.id().clone(),
            version: self.version(),
        }
    }
}
