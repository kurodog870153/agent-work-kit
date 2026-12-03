//! Lazy Preview projections over the same preflight used for publication.

use work_model::*;

use super::{plan, read_task};
use crate::port::RecordStore;

pub fn task_preview_list(store: &impl RecordStore) -> Result<RecordListData, WorkError> {
    Ok(RecordListData {
        ids: store.preview_ids()?,
        catalog: preview_field_catalog()?,
    })
}

pub fn task_preview_get(
    store: &impl RecordStore,
    request: TaskPreviewGetRequest,
) -> Result<TaskPreviewGetData, WorkError> {
    let ids = match request.ids {
        QueryIds::All => store.preview_ids()?,
        QueryIds::Selected(ids) => ids,
    };
    let mut records = Vec::new();
    for id in ids {
        let envelope = plan::task_preview_show(store, &id)?;
        let mut derived = PreviewDerived::default();
        if request.projection.includes("derived.conflict") {
            derived.conflict = Some(match plan::preflight(store, &envelope) {
                Ok(_) => None,
                Err(error)
                    if matches!(
                        error.reason,
                        Reason::VersionConflict
                            | Reason::AlreadyExists
                            | Reason::ApprovalMismatch
                            | Reason::RuleViolation
                    ) =>
                {
                    Some(PreviewConflict {
                        reason: error.reason,
                        records: error.records,
                    })
                }
                Err(error) => return Err(error),
            });
        }
        if request.projection.includes("derived.changes") {
            derived.changes = Some(changes(store, &envelope.preview)?);
        }
        let mut record = TaskPreviewQueryRecord {
            id,
            envelope,
            derived: request.projection.includes("derived").then_some(derived),
        };
        record.select(&request.selections);
        records.push(record);
    }
    Ok(TaskPreviewGetData {
        records,
        projection: request.projection,
    })
}

fn changes(
    store: &impl RecordStore,
    preview: &TaskPreview,
) -> Result<Vec<PreviewChange>, WorkError> {
    let mut result = Vec::new();
    for item in &preview.tasks {
        let mut fields = Vec::new();
        if let (Some(version), Some(after)) = (item.before(), item.candidate()) {
            let before = read_task(store, item.id(), version)?;
            macro_rules! field {
                ($name:ident, $variant:ident) => {
                    if before.specification.$name != after.specification.$name {
                        fields.push(TaskChangedField::$variant);
                    }
                };
            }
            field!(title, Title);
            field!(goal, Goal);
            field!(discussion_refs, DiscussionRefs);
            field!(deliverables, Deliverables);
            field!(constraints, Constraints);
            field!(decisions, Decisions);
            field!(dependencies, Dependencies);
            field!(criteria, Criteria);
            if before.status != after.status {
                fields.push(TaskChangedField::Status);
            }
            if before.revision != after.revision {
                fields.push(TaskChangedField::Revision);
            }
            if before.retirement != after.retirement {
                fields.push(TaskChangedField::Retirement);
            }
        }
        result.push(PreviewChange {
            task_id: item.id().clone(),
            fields,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
