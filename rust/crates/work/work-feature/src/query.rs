//! Read only queries: explicit records and versions, no automatic context expansion.

use std::collections::BTreeMap;

use work_model::{
    QueryIds, QueryRecord, QueryVersion, Reason, RecordGetRequest, RecordId, RecordKind,
    RecordListRequest, RecordStatistics, StoredRecord, WorkError, legal_statuses, stored_status,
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
                        view.derived = Some(crate::task::discussion_derived(
                            store,
                            &view.record,
                            &request.projection,
                        )?)
                    }
                    QueryRecord::Task(view) => {
                        view.derived = Some(crate::task::task_derived(
                            store,
                            &view.record,
                            &request.projection,
                        )?)
                    }
                    QueryRecord::Other(_) => {
                        return Err(WorkError::new(
                            Reason::InvalidRequest,
                            "This record kind has no derived fields.",
                        ));
                    }
                }
            }
            work_model::select_query_record(&mut view, &request.selections);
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

pub fn status(
    store: &impl RecordStore,
) -> Result<BTreeMap<RecordKind, RecordStatistics>, WorkError> {
    let mut summary = BTreeMap::new();
    for kind in RecordKind::ALL {
        let mut counts = legal_statuses(kind)?.map(|values| {
            values
                .into_iter()
                .map(|value| (value, 0))
                .collect::<BTreeMap<_, _>>()
        });
        let mut ids = store.ids(kind)?;
        ids.sort();
        ids.dedup();
        let total = ids.len() as u64;
        for id in ids {
            let version = latest(store, kind, &id)?;
            let record = store.read(kind, &id, version)?;
            check_identity(&record, kind, &id, version)?;
            if let Some(status) = stored_status(&record)? {
                let count = counts
                    .as_mut()
                    .and_then(|values| values.get_mut(status))
                    .ok_or_else(|| {
                        WorkError::new(
                            Reason::InvalidRecord,
                            "Unrecognized serialized record status.",
                        )
                    })?;
                *count += 1;
            }
        }
        summary.insert(
            kind,
            RecordStatistics {
                exists: total > 0,
                total,
                counts,
            },
        );
    }
    Ok(summary)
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
