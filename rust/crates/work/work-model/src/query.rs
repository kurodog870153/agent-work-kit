//! Typed query parameters, bounded statistics and stored-record projections.

use std::collections::BTreeMap;

pub use contract_core::projection::FieldProjection;
use contract_core::projection::comma_values;
use contract_core::schema::{ContractSchema, ScalarLiteral, SchemaDocument, StandardSchema};
use schemars::JsonSchema;
use serde::ser::SerializeSeq;
use serde::{Deserialize, Serialize, Serializer};

use crate::*;
pub use contract_core::schema::FieldCatalog;

pub const RECORD_LIST_RESPONSE: &str = "work-record-list-response";

pub fn query_error(error: contract_core::ContractError) -> WorkError {
    WorkError::new(Reason::InvalidRequest, error.message())
}

/// IDs are normalized once, before any store access.
#[derive(Debug, Clone)]
pub enum QueryIds {
    All,
    Selected(Vec<RecordId>),
}

impl QueryIds {
    pub fn parse(input: &str) -> Result<Self, WorkError> {
        let values = comma_values(input).map_err(query_error)?;
        if values == ["all"] {
            return Ok(Self::All);
        }
        Ok(Self::Selected(
            values
                .iter()
                .map(|value| RecordId::parse(value).map_err(WorkError::from))
                .collect::<Result<_, _>>()?,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryVersion {
    Latest,
    All,
    Number(u32),
}

impl QueryVersion {
    pub fn parse(input: &str) -> Result<Self, WorkError> {
        match input {
            "latest" => Ok(Self::Latest),
            "all" => Ok(Self::All),
            _ if !input.is_empty() && input.chars().all(|c| c.is_ascii_digit()) => input
                .parse()
                .ok()
                .filter(|version| *version > 0)
                .map(Self::Number)
                .ok_or_else(|| {
                    WorkError::new(
                        Reason::InvalidRequest,
                        "Version must be latest, all or a positive u32 integer.",
                    )
                }),
            _ => Err(WorkError::new(
                Reason::InvalidRequest,
                "Version must be latest, all or a positive u32 integer.",
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RecordGetRequest {
    pub kind: RecordKind,
    pub ids: QueryIds,
    pub version: QueryVersion,
    pub projection: FieldProjection,
    pub selections: BTreeMap<String, contract_core::selection::CollectionSelection>,
}

impl RecordGetRequest {
    pub fn parse(
        kind: RecordKind,
        ids: &str,
        version: &str,
        fields: &str,
    ) -> Result<Self, WorkError> {
        let ids = QueryIds::parse(ids).map_err(|error| {
            error.with_diagnostic(contract_core::error::Diagnostic::request(
                "--ids".to_owned(),
                "Comma-separated valid record IDs, or all alone.",
            ))
        })?;
        let version = QueryVersion::parse(version).map_err(|error| {
            error.with_diagnostic(contract_core::error::Diagnostic::request(
                "--version".to_owned(),
                "latest, all or a positive u32 integer (1 through 4294967295).",
            ))
        })?;
        let schema = record_query_schema(kind)?;
        let projection = FieldProjection::parse(&schema, fields, &["id", "version"], &["derived"])
            .map_err(query_error)?;
        if version == QueryVersion::All && projection.includes("derived") {
            return Err(WorkError::new(
                Reason::InvalidRequest,
                "Derived fields are only available for the latest record version.",
            ));
        }
        Ok(Self {
            kind,
            ids,
            version,
            projection,
            selections: BTreeMap::new(),
        })
    }
    pub fn with_selectors(mut self, args: &[String]) -> Result<Self, WorkError> {
        self.selections = contract_core::selection::parse(
            args,
            crate::record_collection_rules(self.kind),
            &self.projection,
        )
        .map_err(query_error)?;
        Ok(self)
    }
}

#[derive(Debug, Clone)]
pub struct RecordListRequest {
    pub kind: RecordKind,
    pub status: Option<String>,
    pub target_kind: Option<RecordKind>,
    pub target_ids: Vec<RecordId>,
    pub discussion_ids: Vec<RecordId>,
    pub task_ids: Vec<RecordId>,
    pub dependency_ids: Vec<RecordId>,
    pub dependent_ids: Vec<RecordId>,
    pub transitive: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RecordListFilters<'a> {
    pub discussion_ids: Option<&'a str>,
    pub task_ids: Option<&'a str>,
    pub target_kind: Option<RecordKind>,
    pub target_ids: Option<&'a str>,
    pub dependency_ids: Option<&'a str>,
    pub dependent_ids: Option<&'a str>,
    pub transitive: bool,
}

impl RecordListRequest {
    pub fn parse(kind: RecordKind, status: Option<&str>) -> Result<Self, WorkError> {
        let request = Self {
            kind,
            status: status.map(str::to_owned),
            target_kind: None,
            target_ids: Vec::new(),
            discussion_ids: Vec::new(),
            task_ids: Vec::new(),
            dependency_ids: Vec::new(),
            dependent_ids: Vec::new(),
            transitive: false,
        };
        request.validate()?;
        Ok(request)
    }
    pub fn with_filters(mut self, filters: RecordListFilters<'_>) -> Result<Self, WorkError> {
        self.discussion_ids = filter_ids(filters.discussion_ids)?;
        self.task_ids = filter_ids(filters.task_ids)?;
        self.target_kind = filters.target_kind;
        self.target_ids = filter_ids(filters.target_ids)?;
        self.dependency_ids = filter_ids(filters.dependency_ids)?;
        self.dependent_ids = filter_ids(filters.dependent_ids)?;
        self.transitive = filters.transitive;
        self.validate()?;
        Ok(self)
    }
    pub fn validate(&self) -> Result<(), WorkError> {
        let invalid = || {
            WorkError::new(
                Reason::InvalidRequest,
                "Invalid filter combination for this record kind.",
            )
        };
        if self.transitive && self.dependency_ids.is_empty() && self.dependent_ids.is_empty() {
            return Err(invalid());
        }
        if (!self.discussion_ids.is_empty()
            && !matches!(
                self.kind,
                RecordKind::Task | RecordKind::RequirementAcceptance
            ))
            || (!self.task_ids.is_empty()
                && !matches!(
                    self.kind,
                    RecordKind::Execution | RecordKind::TaskAcceptance
                ))
            || ((!self.dependency_ids.is_empty()
                || !self.dependent_ids.is_empty()
                || self.transitive)
                && self.kind != RecordKind::Task)
            || ((self.target_kind.is_some() || !self.target_ids.is_empty())
                && self.kind != RecordKind::Correction)
            || (self.target_kind.is_some() == self.target_ids.is_empty())
            || self.target_kind == Some(RecordKind::Correction)
        {
            return Err(invalid());
        }
        if let Some(status) = &self.status {
            let legal = legal_statuses(self.kind)?;
            if !legal.is_some_and(|values| values.contains(status)) {
                return Err(invalid());
            }
        }
        Ok(())
    }
}

fn filter_ids(input: Option<&str>) -> Result<Vec<RecordId>, WorkError> {
    let mut ids = std::collections::BTreeSet::new();
    if let Some(input) = input {
        for value in input.split(',') {
            ids.insert(RecordId::parse(value)?);
        }
    }
    Ok(ids.into_iter().collect())
}

/// Each record kind always appears, with all applicable serialized enum values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordStatistics {
    pub exists: bool,
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<BTreeMap<String, u64>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordListData {
    pub ids: Vec<RecordId>,
    #[serde(flatten)]
    pub catalog: FieldCatalog,
}

impl ContractSchema for RecordListData {}

/// An array response projected at serialization, retaining the actual models.
pub struct RecordGetData {
    pub records: Vec<QueryRecord>,
    pub projection: FieldProjection,
}

impl Serialize for RecordGetData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut array = serializer.serialize_seq(Some(self.records.len()))?;
        for record in &self.records {
            array.serialize_element(&self.projection.project(record))?;
        }
        array.end()
    }
}

pub fn record_query_schema(kind: RecordKind) -> Result<SchemaDocument, WorkError> {
    match kind {
        RecordKind::Discussion => {
            SchemaDocument::for_type::<RecordWithDerived<DiscussionRecord, DiscussionDerived>>()
        }
        RecordKind::Correction => SchemaDocument::for_type::<CorrectionRecord>(),
        RecordKind::Task => {
            SchemaDocument::for_type::<RecordWithDerived<TaskRecord, TaskDerived>>()
        }
        RecordKind::Execution => SchemaDocument::for_type::<ExecutionRecord>(),
        RecordKind::TaskAcceptance => SchemaDocument::for_type::<TaskAcceptanceRecord>(),
        RecordKind::RequirementAcceptance => {
            SchemaDocument::for_type::<RequirementAcceptanceRecord>()
        }
    }
    .map_err(query_error)
}

pub fn legal_statuses(kind: RecordKind) -> Result<Option<Vec<String>>, WorkError> {
    let schema = match kind {
        RecordKind::Discussion => SchemaDocument::for_type::<DiscussionStatus>(),
        RecordKind::Task => SchemaDocument::for_type::<TaskStatus>(),
        RecordKind::Execution => SchemaDocument::for_type::<AttemptResult>(),
        _ => return Ok(None),
    }
    .map_err(query_error)?;
    let StandardSchema::Object(root) = schema.keywords() else {
        return Err(WorkError::new(
            Reason::InvalidRecord,
            "Status schema must describe an enum.",
        ));
    };
    let values = root
        .enum_values
        .as_ref()
        .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "Missing status enum values."))?;
    Ok(Some(
        values
            .iter()
            .map(|value| match value {
                ScalarLiteral::String(value) => Ok(value.clone()),
                _ => Err(WorkError::new(
                    Reason::InvalidRecord,
                    "Invalid status enum value.",
                )),
            })
            .collect::<Result<_, _>>()?,
    ))
}

/// The state of an Execution is its last stored attempt result, never its count.
pub fn stored_status(record: &StoredRecord) -> Result<Option<&'static str>, WorkError> {
    Ok(Some(match record {
        StoredRecord::Discussion(record) => match record.status {
            DiscussionStatus::Open => "open",
            DiscussionStatus::Closed => "closed",
        },
        StoredRecord::Task(record) => match record.status {
            TaskStatus::Open => "open",
            TaskStatus::Completed => "completed",
            TaskStatus::Retired => "retired",
        },
        StoredRecord::Execution(record) => match record
            .attempts
            .last()
            .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "Execution has no attempts."))?
            .result
        {
            AttemptResult::Succeeded => "succeeded",
            AttemptResult::Failed => "failed",
            AttemptResult::Interrupted => "interrupted",
        },
        _ => return Ok(None),
    }))
}

pub fn record_query_contracts()
-> contract_core::ContractResult<Vec<contract_core::model::ContractRecord>> {
    use contract_core::model::{ContractKind, ContractRecord};
    Ok(vec![
        ContractRecord::for_type::<RecordListData>(RECORD_LIST_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_projected_array::<
            RecordWithDerived<DiscussionRecord, DiscussionDerived>,
        >("work-discussion-get-response", &["id", "version"])?,
        ContractRecord::for_projected_array::<CorrectionRecord>(
            "work-correction-get-response",
            &["id", "version"],
        )?,
        ContractRecord::for_projected_array::<RecordWithDerived<TaskRecord, TaskDerived>>(
            "work-task-get-response",
            &["id", "version"],
        )?,
        ContractRecord::for_projected_array::<ExecutionRecord>(
            "work-execution-get-response",
            &["id", "version"],
        )?,
        ContractRecord::for_projected_array::<TaskAcceptanceRecord>(
            "work-task-acceptance-get-response",
            &["id", "version"],
        )?,
        ContractRecord::for_projected_array::<RequirementAcceptanceRecord>(
            "work-requirement-acceptance-get-response",
            &["id", "version"],
        )?,
    ])
}
