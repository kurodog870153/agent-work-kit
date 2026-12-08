//! Read only queries: explicit records and versions, no automatic context expansion.

use work_model::{
    AttemptResult, CountedRecordStatistics, DiscussionStatus, QueryIds, QueryRecord, QueryVersion,
    Reason, RecordGetRequest, RecordId, RecordKind, RecordListRequest, RecordStatistics,
    StatusCount, StoredRecord, TaskStatus, WorkError, WorkStatistics, stored_status,
};

use crate::RecordStore;
use crate::usecase::{latest, not_found};

mod relations;

pub fn get_records(
    store: &impl RecordStore,
    request: &RecordGetRequest,
) -> Result<Vec<QueryRecord>, WorkError> {
    let mut ids = match &request.ids {
        QueryIds::All => store.ids(request.kind)?,
        QueryIds::Selected(ids) => ids.clone(),
    };
    ids.sort();
    ids.dedup();
    let mut records = Vec::new();
    for id in ids {
        let newest = latest(store, request.kind, &id)?;
        let versions = match request.version {
            QueryVersion::Latest => newest..=newest,
            QueryVersion::All => 1..=newest,
            QueryVersion::Number(version) if version <= newest => version..=version,
            QueryVersion::Number(_) => return Err(not_found(request.kind, &id)),
        };
        for version in versions {
            if request.projection.includes("derived") && version != newest {
                return Err(WorkError::new(
                    Reason::InvalidRequest,
                    "Derived fields are only available for the latest record version.",
                ));
            }
            let record = store.read(request.kind, &id, version)?;
            check_identity(&record, request.kind, &id, version)?;
            let mut view = QueryRecord::from(record);
            if request.projection.includes("derived") {
                match &mut view {
                    QueryRecord::Discussion(view) => {
                        view.derived = Some(crate::task::discussion_derived(store, &view.record)?)
                    }
                    QueryRecord::Task(view) => {
                        view.derived = Some(crate::task::task_derived(store, &view.record)?)
                    }
                    QueryRecord::Other(_) => {
                        return Err(WorkError::new(
                            Reason::InvalidRequest,
                            "This record kind has no derived fields.",
                        ));
                    }
                }
            }
            records.push(view);
        }
    }
    Ok(records)
}

pub fn list_record_ids(
    store: &impl RecordStore,
    request: &RecordListRequest,
) -> Result<Vec<RecordId>, WorkError> {
    request.validate()?;
    let mut ids = store.ids(request.kind)?;
    ids.sort();
    ids.dedup();
    ids = relations::filtered_ids(store, request, ids)?;
    let mut selected = Vec::new();
    for id in ids {
        let version = latest(store, request.kind, &id)?;
        let record = store.read(request.kind, &id, version)?;
        check_identity(&record, request.kind, &id, version)?;
        let actual_status = stored_status(&record)?;
        if request
            .status
            .as_deref()
            .is_none_or(|status| actual_status == Some(status))
        {
            selected.push(id);
        }
    }
    Ok(selected)
}

pub fn status(store: &impl RecordStore) -> Result<WorkStatistics, WorkError> {
    Ok(WorkStatistics {
        discussion: counted_status(
            store,
            RecordKind::Discussion,
            [DiscussionStatus::Open, DiscussionStatus::Closed],
            |record| match record {
                StoredRecord::Discussion(record) => Some(record.status),
                _ => None,
            },
        )?,
        correction: record_statistics(store, RecordKind::Correction, |_| Ok(()))?,
        task: counted_status(
            store,
            RecordKind::Task,
            [TaskStatus::Open, TaskStatus::Completed, TaskStatus::Retired],
            |record| match record {
                StoredRecord::Task(record) => Some(record.status),
                _ => None,
            },
        )?,
        execution: counted_status(
            store,
            RecordKind::Execution,
            [
                AttemptResult::Succeeded,
                AttemptResult::Failed,
                AttemptResult::Interrupted,
            ],
            |record| match record {
                StoredRecord::Execution(record) => {
                    record.attempts.last().map(|attempt| attempt.result)
                }
                _ => None,
            },
        )?,
        task_acceptance: record_statistics(store, RecordKind::TaskAcceptance, |_| Ok(()))?,
        requirement_acceptance: record_statistics(
            store,
            RecordKind::RequirementAcceptance,
            |_| Ok(()),
        )?,
    })
}

fn counted_status<S: PartialEq, const N: usize>(
    store: &impl RecordStore,
    kind: RecordKind,
    statuses: [S; N],
    status_of: impl Fn(StoredRecord) -> Option<S>,
) -> Result<CountedRecordStatistics<S>, WorkError> {
    let mut counts = statuses.map(|status| StatusCount { status, count: 0 });
    let stats = record_statistics(store, kind, |record| {
        let status = status_of(record).ok_or_else(|| {
            WorkError::new(Reason::InvalidRecord, "Record has no applicable status.")
        })?;
        let count = counts
            .iter_mut()
            .find(|count| count.status == status)
            .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "Unrecognized record status."))?;
        count.count += 1;
        Ok(())
    })?;
    Ok(CountedRecordStatistics {
        exists: stats.exists,
        total: stats.total,
        counts: Vec::from(counts),
    })
}

fn record_statistics(
    store: &impl RecordStore,
    kind: RecordKind,
    mut inspect: impl FnMut(StoredRecord) -> Result<(), WorkError>,
) -> Result<RecordStatistics, WorkError> {
    let mut ids = store.ids(kind)?;
    ids.sort();
    ids.dedup();
    let total = ids.len() as u64;
    for id in ids {
        let version = latest(store, kind, &id)?;
        let record = store.read(kind, &id, version)?;
        check_identity(&record, kind, &id, version)?;
        inspect(record)?;
    }
    Ok(RecordStatistics {
        exists: total > 0,
        total,
    })
}

fn check_identity(
    record: &StoredRecord,
    kind: RecordKind,
    id: &RecordId,
    version: u32,
) -> Result<(), WorkError> {
    if record.kind() != kind || record.id() != id || record.version() != version {
        return Err(WorkError::new(
            Reason::InvalidRecord,
            "Record does not match its stored identity.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
