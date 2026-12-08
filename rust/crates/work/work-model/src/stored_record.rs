//! Fixed formal record variants shared by validation and storage.

use contract_core::model::{ContractKind, ContractRecord};
use serde::{Deserialize, Serialize};

use crate::{
    CORRECTION_SCHEMA, CollectionScope, CorrectionRecord, DISCUSSION_SCHEMA, DiscussionRecord,
    EXECUTION_SCHEMA, ExecutionRecord, REQUIREMENT_ACCEPTANCE_SCHEMA, RecordEnvelope, RecordId,
    RecordKind, RecordRef, RequirementAcceptanceRecord, TASK_ACCEPTANCE_SCHEMA, TASK_SCHEMA,
    TaskAcceptanceRecord, TaskRecord,
};

/// A formal schema selected before decoding the corresponding record object.
#[derive(Debug, Clone, Copy)]
pub struct StoredRecordSchema(RecordKind);

macro_rules! stored_records {
    ($($variant:ident($record:ty) => $schema:ident),+ $(,)?) => {
        /// One published version of a record, typed by kind.
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
        #[serde(untagged)]
        pub enum StoredRecord {
            $($variant($record)),+
        }

        impl StoredRecord {
            pub fn kind(&self) -> RecordKind {
                match self {
                    $(Self::$variant(_) => RecordKind::$variant),+
                }
            }
        }

        impl StoredRecordSchema {
            pub fn from_id(schema: &str) -> Option<Self> {
                match schema {
                    $($schema => Some(Self(RecordKind::$variant)),)+
                    _ => None,
                }
            }

            pub fn contracts() -> contract_core::ContractResult<Vec<ContractRecord>> {
                RecordKind::ALL.into_iter().map(|kind| match kind {
                    $(RecordKind::$variant => ContractRecord::for_type::<RecordEnvelope<$record>>(
                        $schema,
                        ContractKind::Artifact,
                    )),+
                }).collect()
            }
        }

        impl<'de> serde::de::DeserializeSeed<'de> for StoredRecordSchema {
            type Value = StoredRecord;

            fn deserialize<D: serde::Deserializer<'de>>(
                self,
                decoder: D,
            ) -> Result<StoredRecord, D::Error> {
                match self.0 {
                    $(RecordKind::$variant => <$record>::deserialize(decoder).map(StoredRecord::$variant)),+
                }
            }
        }

        macro_rules! each_record {
            ($value:expr, $item:ident => $body:expr) => {
                match $value {
                    $(StoredRecord::$variant($item) => $body),+
                }
            };
        }
    };
}

stored_records! {
    Discussion(DiscussionRecord) => DISCUSSION_SCHEMA,
    Correction(CorrectionRecord) => CORRECTION_SCHEMA,
    Task(TaskRecord) => TASK_SCHEMA,
    Execution(ExecutionRecord) => EXECUTION_SCHEMA,
    TaskAcceptance(TaskAcceptanceRecord) => TASK_ACCEPTANCE_SCHEMA,
    RequirementAcceptance(RequirementAcceptanceRecord) => REQUIREMENT_ACCEPTANCE_SCHEMA,
}

impl StoredRecord {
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
