//! Independent on-demand formal-record derived fields, sharing formal validity.

use std::collections::{BTreeMap, BTreeSet};

use work_model::{
    AcceptanceStatus, CollectionScope, DiscussionDerived, DiscussionRecord, ExecutionBlocker,
    ExecutionBlockerReason, FieldProjection, Reason, RecordId, RecordKind, RequirementScope,
    RequirementStatus, RequirementTaskCoverage, TaskDerived, TaskRecord, TaskStatus, WorkError,
    acceptance_status,
};

use super::validity::{
    covers_reference, dependency_histories, effective_criteria, effective_requirement,
    empty_review, task_basis_details,
};
use super::{acceptance_of_discussion, acceptance_of_task, read_task, task_history};
use crate::RecordStore;
use crate::usecase::read_discussion;

pub(crate) fn task_derived(
    store: &impl RecordStore,
    task: &TaskRecord,
    fields: &FieldProjection,
) -> Result<TaskDerived, WorkError> {
    let mut derived = TaskDerived::default();
    if fields.includes("derived.criteria") {
        let history = task_history(store, &task.id)?;
        let acceptance = acceptance_of_task(store, &task.id)?;
        derived.criteria = Some(effective_criteria(store, &history, acceptance.as_ref())?.0);
    }
    let blockers = fields.includes("derived.execution_blockers");
    let other = fields.includes("derived.other_changes");
    if blockers || other {
        let mut review = empty_review();
        let basis =
            task_basis_details(store, task, if blockers { Some(&mut review) } else { None })?;
        if other {
            derived.other_changes = Some(basis.other_changes);
        }
        if blockers {
            let mut result = Vec::new();
            if task.status != TaskStatus::Open {
                result.push(ExecutionBlocker {
                    kind: RecordKind::Task,
                    id: task.id.clone(),
                    reason: ExecutionBlockerReason::TaskNotOpen,
                    targets: None,
                });
            }
            for change in basis.direct_changes {
                result.push(ExecutionBlocker {
                    kind: RecordKind::Discussion,
                    id: change.discussion_id,
                    reason: ExecutionBlockerReason::ReferencedStateChanged,
                    targets: Some(change.targets),
                });
            }
            let histories = dependency_histories(store, task)?;
            verify_prerequisite_graph(&histories)?;
            let mut own = BTreeMap::new();
            for (id, history) in &histories {
                let current = history.last().ok_or_else(|| {
                    WorkError::new(Reason::InvalidRecord, "Empty prerequisite history.")
                })?;
                let acceptance = acceptance_of_task(store, id)?;
                let states = effective_criteria(store, history, acceptance.as_ref())?.0;
                own.insert(
                    id.clone(),
                    current.status == TaskStatus::Completed
                        && states
                            .iter()
                            .all(|state| state.status == AcceptanceStatus::Passed),
                );
            }
            let mut available = BTreeMap::new();
            for id in histories.keys() {
                if !prerequisite_available(id, &histories, &own, &mut available)? {
                    result.push(ExecutionBlocker {
                        kind: RecordKind::Task,
                        id: id.clone(),
                        reason: ExecutionBlockerReason::PrerequisiteNotAccepted,
                        targets: None,
                    });
                }
            }
            derived.execution_blockers = Some(result);
        }
    }
    Ok(derived)
}

fn verify_prerequisite_graph(
    histories: &BTreeMap<RecordId, Vec<TaskRecord>>,
) -> Result<(), WorkError> {
    fn visit(
        id: &RecordId,
        histories: &BTreeMap<RecordId, Vec<TaskRecord>>,
        active: &mut BTreeSet<RecordId>,
        visited: &mut BTreeSet<RecordId>,
    ) -> Result<(), WorkError> {
        if visited.contains(id) {
            return Ok(());
        }
        if !active.insert(id.clone()) {
            return Err(WorkError::new(
                Reason::InvalidRecord,
                "Cyclic TASK dependency.",
            ));
        }
        let current = histories
            .get(id)
            .and_then(|history| history.last())
            .ok_or_else(|| {
                WorkError::new(Reason::InvalidRecord, "Missing prerequisite history.")
            })?;
        for dependency in &current.specification.dependencies {
            visit(dependency, histories, active, visited)?;
        }
        active.remove(id);
        visited.insert(id.clone());
        Ok(())
    }
    let mut visited = BTreeSet::new();
    for id in histories.keys() {
        visit(id, histories, &mut BTreeSet::new(), &mut visited)?;
    }
    Ok(())
}

fn prerequisite_available(
    id: &RecordId,
    histories: &BTreeMap<RecordId, Vec<TaskRecord>>,
    own: &BTreeMap<RecordId, bool>,
    computed: &mut BTreeMap<RecordId, bool>,
) -> Result<bool, WorkError> {
    if let Some(value) = computed.get(id) {
        return Ok(*value);
    }
    let current = histories
        .get(id)
        .and_then(|history| history.last())
        .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "Missing prerequisite history."))?;
    let mut valid = own.get(id).copied().unwrap_or(false);
    for dependency in &current.specification.dependencies {
        valid &= prerequisite_available(dependency, histories, own, computed)?;
    }
    computed.insert(id.clone(), valid);
    Ok(valid)
}

pub(crate) fn discussion_derived(
    store: &impl RecordStore,
    discussion: &DiscussionRecord,
    fields: &FieldProjection,
) -> Result<DiscussionDerived, WorkError> {
    let mut derived = DiscussionDerived::default();
    if fields.includes("derived.coverage") {
        let mut coverage: Vec<_> = discussion
            .current_state
            .requirements
            .iter()
            .map(|item| RequirementTaskCoverage {
                requirement_id: item.id.clone(),
                task_ids: Vec::new(),
            })
            .collect();
        if !coverage.is_empty() {
            for item in store.related_refs(&CollectionScope::TasksForDiscussion {
                discussion_id: discussion.id.clone(),
            })? {
                let task = read_task(store, &item.id, item.version)?;
                for reference in &task.specification.discussion_refs {
                    if reference.id == discussion.id
                        && covers_reference(store, &task, reference, discussion.version)?
                    {
                        for row in &mut coverage {
                            if reference.requirements.contains(&row.requirement_id) {
                                row.task_ids.push(task.id.clone());
                            }
                        }
                    }
                }
            }
        }
        for row in &mut coverage {
            row.task_ids.sort();
            row.task_ids.dedup();
        }
        derived.coverage = Some(coverage);
    }
    let overall = fields.includes("derived.overall");
    let requirements = fields.includes("derived.requirements");
    if requirements {
        derived.requirements = Some(Vec::new());
    }
    if overall || (requirements && !discussion.current_state.requirements.is_empty()) {
        if let Some(acceptance) = acceptance_of_discussion(store, &discussion.id)? {
            let mut ids: BTreeSet<_> = store
                .related_refs(&CollectionScope::TasksForDiscussion {
                    discussion_id: discussion.id.clone(),
                })?
                .into_iter()
                .map(|item| item.id)
                .collect();
            for conclusion in &acceptance.conclusions {
                ids.extend(conclusion.task_refs.iter().map(|item| item.id.clone()));
            }
            let tasks = ids
                .iter()
                .map(|id| task_history(store, id))
                .collect::<Result<Vec<_>, _>>()?;
            let history = (1..=discussion.version)
                .map(|version| read_discussion(store, &discussion.id, version))
                .collect::<Result<Vec<_>, _>>()?;
            if overall {
                derived.overall = Some(acceptance_status(
                    &effective_requirement(
                        store,
                        &acceptance,
                        &tasks,
                        &RequirementScope::Discussion,
                        &history,
                    )?
                    .0,
                ));
            }
            if requirements {
                let mut statuses = Vec::new();
                for item in &discussion.current_state.requirements {
                    let scope = RequirementScope::Requirement {
                        requirement_id: item.id.clone(),
                    };
                    let state =
                        effective_requirement(store, &acceptance, &tasks, &scope, &history)?.0;
                    statuses.push(RequirementStatus {
                        requirement_id: item.id.clone(),
                        status: acceptance_status(&state),
                    });
                }
                derived.requirements = Some(statuses);
            }
        } else {
            if overall {
                derived.overall = Some(AcceptanceStatus::Missing);
            }
            if requirements {
                derived.requirements = Some(
                    discussion
                        .current_state
                        .requirements
                        .iter()
                        .map(|item| RequirementStatus {
                            requirement_id: item.id.clone(),
                            status: AcceptanceStatus::Missing,
                        })
                        .collect(),
                );
            }
        }
    }
    Ok(derived)
}

#[cfg(test)]
mod tests;
