//! Revalidate a persisted candidate against its immutable before-state.

use work_model::{
    ItemChanges, RecordId, ReferenceChanges, TASK_CREATE_SCHEMA, TASK_RETIRE_SCHEMA,
    TASK_REVISE_SCHEMA, TaskChanges, TaskCreateRequest, TaskPlanItem, TaskRecord,
    TaskRetireRequest, TaskReviseRequest, TaskSpecification, WorkError,
};

use super::{new_task, retire_task, revise_task, violation};

fn item_changes<T: Clone + PartialEq>(
    before: &[T],
    after: &[T],
    id: fn(&T) -> &str,
) -> ItemChanges<T> {
    ItemChanges {
        add: after
            .iter()
            .filter(|item| !before.iter().any(|old| id(old) == id(item)))
            .cloned()
            .collect(),
        update: after
            .iter()
            .filter(|item| before.iter().any(|old| id(old) == id(item) && old != *item))
            .cloned()
            .collect(),
        remove: before
            .iter()
            .filter(|item| !after.iter().any(|new| id(new) == id(item)))
            .map(|item| id(item).to_owned())
            .collect(),
    }
}

fn reference_changes(before: &[RecordId], after: &[RecordId]) -> ReferenceChanges {
    ReferenceChanges {
        add: after
            .iter()
            .filter(|item| !before.contains(item))
            .cloned()
            .collect(),
        remove: before
            .iter()
            .filter(|item| !after.contains(item))
            .cloned()
            .collect(),
    }
}

fn specification_changes(before: &TaskSpecification, after: &TaskSpecification) -> TaskChanges {
    TaskChanges {
        title: (before.title != after.title).then(|| after.title.clone()),
        goal: (before.goal != after.goal).then(|| after.goal.clone()),
        discussion_refs: item_changes(&before.discussion_refs, &after.discussion_refs, |item| {
            item.id.as_str()
        }),
        deliverables: item_changes(&before.deliverables, &after.deliverables, |item| &item.id),
        constraints: item_changes(&before.constraints, &after.constraints, |item| &item.id),
        decisions: item_changes(&before.decisions, &after.decisions, |item| &item.id),
        dependencies: reference_changes(&before.dependencies, &after.dependencies),
        criteria: item_changes(&before.criteria, &after.criteria, |item| &item.id),
        source_ids: reference_changes(&before.source_ids, &after.source_ids),
    }
}

/// A valid hash is not proof of a legal candidate. Reuse the creation,
/// revision and retirement rules without persisting or accepting the original draft.
pub fn validate_candidate(item: &TaskPlanItem, history: &[TaskRecord]) -> Result<(), WorkError> {
    let (actual, expected) = match item {
        TaskPlanItem::Create { candidate } => (
            candidate,
            new_task(TaskCreateRequest {
                schema: TASK_CREATE_SCHEMA.to_owned(),
                id: candidate.id.clone(),
                specification: candidate.specification.clone(),
            })?,
        ),
        TaskPlanItem::Revise {
            expected_version,
            candidate,
        } => {
            let base = history
                .last()
                .ok_or_else(|| violation("missing TASK before-state"))?;
            let revision = candidate
                .revision
                .as_ref()
                .ok_or_else(|| violation("missing revision"))?;
            (
                candidate,
                revise_task(
                    base,
                    TaskReviseRequest {
                        schema: TASK_REVISE_SCHEMA.to_owned(),
                        id: candidate.id.clone(),
                        expected_version: *expected_version,
                        reason: revision.reason.clone(),
                        changes: specification_changes(
                            &base.specification,
                            &candidate.specification,
                        ),
                        reconfirm_criteria: revision.affected_criteria.clone(),
                        reconfirm_requirements: revision.reconfirm_requirements.clone(),
                    },
                    history,
                )?,
            )
        }
        TaskPlanItem::Retire {
            expected_version,
            candidate,
        } => {
            let base = history
                .last()
                .ok_or_else(|| violation("missing TASK before-state"))?;
            let retirement = candidate
                .retirement
                .as_ref()
                .ok_or_else(|| violation("missing retirement"))?;
            (
                candidate,
                retire_task(
                    base,
                    TaskRetireRequest {
                        schema: TASK_RETIRE_SCHEMA.to_owned(),
                        id: candidate.id.clone(),
                        expected_version: *expected_version,
                        reason: retirement.reason.clone(),
                    },
                )?,
            )
        }
        TaskPlanItem::Keep { .. } => return Ok(()),
    };
    if actual != &expected {
        return Err(violation("persisted TASK candidate is not canonical"));
    }
    Ok(())
}
