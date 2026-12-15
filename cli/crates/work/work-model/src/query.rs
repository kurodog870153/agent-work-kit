//! Typed query parameters, bounded statistics and stored-record projections.

pub use contract_core::projection::FieldProjection;
use contract_core::projection::comma_values;
use contract_core::schema::{ContractSchema, ScalarLiteral, SchemaDocument, StandardSchema};
use schemars::JsonSchema;
use serde::ser::SerializeSeq;
use serde::{Deserialize, Serialize, Serializer};

use crate::*;

pub const RECORD_LIST_RESPONSE: &str = "work-record-list-response";

pub fn query_error(error: contract_core::ContractError) -> WorkError {
    WorkError::new(Reason::InvalidRequest, error.message())
}

/// IDs are normalized once, before any store access.
#[derive(Debug, Clone)]
pub struct QueryIds(Vec<RecordId>);

impl QueryIds {
    pub fn parse(input: &str) -> Result<Self, WorkError> {
        let ids = comma_values(input)
            .map_err(query_error)
            .and_then(|values| {
                values
                    .iter()
                    .map(|value| RecordId::parse(value).map_err(WorkError::from))
                    .collect()
            })
            .map_err(|error| {
                error.with_diagnostic(contract_core::error::Diagnostic::request(
                    "--ids".to_owned(),
                    "Comma-separated exact record IDs.",
                ))
            })?;
        Ok(Self(ids))
    }

    pub fn as_slice(&self) -> &[RecordId] {
        &self.0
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
}

impl RecordGetRequest {
    pub fn parse(
        kind: RecordKind,
        ids: &str,
        version: &str,
        fields: &str,
    ) -> Result<Self, WorkError> {
        let ids = QueryIds::parse(ids)?;
        let version = QueryVersion::parse(version).map_err(|error| {
            error.with_diagnostic(contract_core::error::Diagnostic::request(
                "--version".to_owned(),
                "latest, all or a positive u32 integer (1 through 4294967295).",
            ))
        })?;
        let schema = record_query_schema(kind)?;
        let projection =
            FieldProjection::parse_root(&schema, fields, &["id", "version"], &["derived"])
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
        })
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

/// Statistics for a record kind that has no status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordStatistics {
    /// Whether at least one current record exists.
    pub exists: bool,
    /// Number of current records of this kind.
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// Identifiers of records in the requested latest-state collection.
pub struct RecordListData {
    /// Matching record identifiers.
    pub ids: Vec<RecordId>,
}

impl contract_core::model::PublicContract for RecordListData {
    const ID: &'static str = RECORD_LIST_RESPONSE;
    const KIND: contract_core::model::ContractKind = contract_core::model::ContractKind::Response;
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
    query_schema(kind, false).map_err(query_error)
}

fn query_schema(
    kind: RecordKind,
    projected: bool,
) -> contract_core::ContractResult<SchemaDocument> {
    fn schema<T: schemars::JsonSchema>(
        projected: bool,
    ) -> contract_core::ContractResult<SchemaDocument> {
        if projected {
            SchemaDocument::for_projected_array::<T>(&["id", "version"])
        } else {
            SchemaDocument::for_type::<T>()
        }
    }

    match kind {
        RecordKind::Discussion => {
            schema::<RecordWithDerived<DiscussionRecord, DiscussionDerived>>(projected)
        }
        RecordKind::Correction => schema::<CorrectionRecord>(projected),
        RecordKind::Task => schema::<RecordWithDerived<TaskRecord, TaskDerived>>(projected),
        RecordKind::Execution => schema::<ExecutionRecord>(projected),
        RecordKind::TaskAcceptance => schema::<TaskAcceptanceRecord>(projected),
        RecordKind::RequirementAcceptance => schema::<RequirementAcceptanceRecord>(projected),
    }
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

pub const fn record_get_response_id(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Discussion => "work-discussion-get-response",
        RecordKind::Correction => "work-correction-get-response",
        RecordKind::Task => "work-task-get-response",
        RecordKind::Execution => "work-execution-get-response",
        RecordKind::TaskAcceptance => "work-task-acceptance-get-response",
        RecordKind::RequirementAcceptance => "work-requirement-acceptance-get-response",
    }
}

pub fn record_query_contracts()
-> contract_core::ContractResult<Vec<contract_core::model::ContractRecord>> {
    use contract_core::model::{ContractDescription, ContractKind, ContractRecord, PublicContract};
    let mut contracts = vec![RecordListData::contract()?];
    for kind in RecordKind::ALL {
        contracts.push(ContractRecord {
            description: ContractDescription {
                id: record_get_response_id(kind).to_owned(),
                kind: ContractKind::Response,
                caller_constructible: false,
            },
            schema: query_schema(kind, true)?,
        });
    }
    Ok(contracts)
}
