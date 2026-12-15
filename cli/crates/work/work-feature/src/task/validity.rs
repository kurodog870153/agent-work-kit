//! Current validity is a projection, never a mutation of historical evidence.

use std::collections::{BTreeMap, BTreeSet};

use work_model::{
    AcceptanceStatus, CollectionPrecondition, CollectionScope, CriterionState, DiscussionRecord,
    Reason, RecordId, RecordKind, RecordRef, RequirementAcceptanceRecord, RequirementScope,
    RequirementState, ReviewedDependencies, StateTarget, TaskAcceptanceRecord, TaskRecord,
    TaskStatus, Verdict, WorkError,
};
use work_operations::{check_record_refs, scoped_requirement_state};

use super::{acceptance_of_task, only, prerequisite_conditions, states_at, task_history};
use crate::port::RecordStore;
use crate::usecase::{latest, read_discussion};

pub(super) fn empty_review() -> ReviewedDependencies {
    ReviewedDependencies {
        records: Vec::new(),
        collections: Vec::new(),
    }
}

/// Observe the exact subject and correction collection. Never silently ignore
/// a correction to an older reviewed snapshot of that subject.
pub(super) fn observe(
    store: &impl RecordStore,
    review: &mut ReviewedDependencies,
    kind: RecordKind,
    id: &RecordId,
    version: u32,
) -> Result<Vec<RecordRef>, WorkError> {
    store.read(kind, id, version)?;
    review.records.push(only(kind, id, Some(version)));
    let scope = CollectionScope::CorrectionsForRecord {
        target_kind: kind,
        target_id: id.clone(),
    };
    let expected = store.related_refs(&scope)?;
    for correction in &expected {
        store.read(RecordKind::Correction, &correction.id, correction.version)?;
        review.records.push(only(
            RecordKind::Correction,
            &correction.id,
            Some(correction.version),
        ));
    }
    review.collections.push(CollectionPrecondition {
        scope,
        expected: expected.clone(),
    });
    Ok(expected)
}

pub(super) fn append_review(to: &mut ReviewedDependencies, from: ReviewedDependencies) {
    to.records.extend(from.records);
    to.collections.extend(from.collections);
}

/// Changes after a pinned version, including changes later reverted.
/// Rust reports structural facts; Host interprets unrelated or semantic impact.
pub(super) fn changes_since(
    store: &impl RecordStore,
    pinned: &DiscussionRecord,
    newest: u32,
) -> Result<Vec<StateTarget>, WorkError> {
    let mut changed = BTreeSet::new();
    let mut before = pinned.clone();
    if pinned.version >= newest {
        return Ok(Vec::new());
    }
    for version in (pinned.version + 1)..=newest {
        let after = read_discussion(store, &pinned.id, version)?;
        if before.current_state.goal != after.current_state.goal {
            changed.insert(StateTarget::Goal);
        }
        for item in before
            .current_state
            .requirements
            .iter()
            .chain(after.current_state.requirements.iter())
        {
            if before
                .current_state
                .requirements
                .iter()
                .find(|other| other.id == item.id)
                != after
                    .current_state
                    .requirements
                    .iter()
                    .find(|other| other.id == item.id)
            {
                changed.insert(StateTarget::Requirement {
                    id: item.id.clone(),
                });
            }
        }
        for item in before
            .current_state
            .constraints
            .iter()
            .chain(after.current_state.constraints.iter())
        {
            if before
                .current_state
                .constraints
                .iter()
                .find(|other| other.id == item.id)
                != after
                    .current_state
                    .constraints
                    .iter()
                    .find(|other| other.id == item.id)
            {
                changed.insert(StateTarget::Constraint {
                    id: item.id.clone(),
                });
            }
        }
        for item in before
            .current_state
            .decisions
            .iter()
            .chain(after.current_state.decisions.iter())
        {
            if before
                .current_state
                .decisions
                .iter()
                .find(|other| other.id == item.id)
                != after
                    .current_state
                    .decisions
                    .iter()
                    .find(|other| other.id == item.id)
            {
                changed.insert(StateTarget::Decision {
                    id: item.id.clone(),
                });
            }
        }
        before = after;
    }
    Ok(changed.into_iter().collect())
}

pub(super) fn direct_change(reference: &work_model::DiscussionRef, target: &StateTarget) -> bool {
    match target {
        StateTarget::Goal => false,
        StateTarget::Requirement { id } => reference.requirements.contains(id),
        StateTarget::Constraint { id } => reference.constraints.contains(id),
        StateTarget::Decision { id } => reference.decisions.contains(id),
    }
}

/// Shared structural coverage rule for planning and approval.
pub(super) fn covers_reference(
    store: &impl RecordStore,
    task: &TaskRecord,
    reference: &work_model::DiscussionRef,
    version: u32,
) -> Result<bool, WorkError> {
    if task.status == TaskStatus::Retired || reference.version > version {
        return Ok(false);
    }
    let pinned = read_discussion(store, &reference.id, reference.version)?;
    Ok(!changes_since(store, &pinned, version)?
        .iter()
        .any(|target| direct_change(reference, target)))
}

/// Only referenced effective items create automatic structural invalidation.
/// New constraints, goals and other items remain visible for Host review.
pub(super) struct TaskBasisDetails {
    pub direct_changes: Vec<work_model::DiscussionChanges>,
    pub other_changes: Vec<work_model::DiscussionChanges>,
    pub corrections: Vec<RecordRef>,
}

pub(super) fn task_basis_details(
    store: &impl RecordStore,
    task: &TaskRecord,
    mut review: Option<&mut ReviewedDependencies>,
) -> Result<TaskBasisDetails, WorkError> {
    let mut corrections = if let Some(review) = review.as_deref_mut() {
        observe(store, review, RecordKind::Task, &task.id, task.version)?
    } else {
        Vec::new()
    };
    let mut direct_changes = Vec::new();
    let mut other_changes = Vec::new();
    for reference in &task.specification.discussion_refs {
        let pinned = read_discussion(store, &reference.id, reference.version)?;
        let newest = latest(store, RecordKind::Discussion, &reference.id)?;
        if let Some(review) = review.as_deref_mut() {
            corrections.extend(observe(
                store,
                review,
                RecordKind::Discussion,
                &reference.id,
                newest,
            )?);
        }
        let (direct, other): (Vec<_>, Vec<_>) = changes_since(store, &pinned, newest)?
            .into_iter()
            .partition(|target| direct_change(reference, target));
        if !direct.is_empty() {
            direct_changes.push(work_model::DiscussionChanges {
                discussion_id: reference.id.clone(),
                targets: direct,
            });
        }
        if !other.is_empty() {
            other_changes.push(work_model::DiscussionChanges {
                discussion_id: reference.id.clone(),
                targets: other,
            });
        }
    }
    Ok(TaskBasisDetails {
        direct_changes,
        other_changes,
        corrections,
    })
}

pub(super) fn task_basis(
    store: &impl RecordStore,
    task: &TaskRecord,
    review: &mut ReviewedDependencies,
) -> Result<(bool, Vec<RecordRef>), WorkError> {
    let details = task_basis_details(store, task, Some(review))?;
    Ok((!details.direct_changes.is_empty(), details.corrections))
}

pub(super) fn observe_executions(
    store: &impl RecordStore,
    task_id: &RecordId,
    review: &mut ReviewedDependencies,
    corrections: &mut Vec<RecordRef>,
) -> Result<(), WorkError> {
    let scope = CollectionScope::ExecutionsForTask {
        task_id: task_id.clone(),
    };
    let executions = store.related_refs(&scope)?;
    for item in &executions {
        corrections.extend(observe(store, review, item.kind, &item.id, item.version)?);
    }
    review.collections.push(CollectionPrecondition {
        scope,
        expected: executions,
    });
    Ok(())
}

/// Read only the reachable hard-dependency component. Preserve both direct
/// and transitive dependencies for Host impact review; do not infer semantic impact.
pub(super) fn dependency_histories(
    store: &impl RecordStore,
    task: &TaskRecord,
) -> Result<BTreeMap<RecordId, Vec<TaskRecord>>, WorkError> {
    enum Visit {
        Enter(RecordId),
        Leave(RecordId),
    }

    let mut active = BTreeSet::from([task.id.clone()]);
    let mut pending: Vec<_> = task
        .specification
        .dependencies
        .iter()
        .cloned()
        .map(Visit::Enter)
        .collect();
    let mut histories = BTreeMap::new();
    while let Some(visit) = pending.pop() {
        let id = match visit {
            Visit::Enter(id) => id,
            Visit::Leave(id) => {
                active.remove(&id);
                continue;
            }
        };
        if active.contains(&id) {
            return Err(
                WorkError::new(Reason::InvalidRecord, "cyclic TASK dependency")
                    .with_record(RecordKind::Task, &id),
            );
        }
        if histories.contains_key(&id) {
            continue;
        }
        let history = task_history(store, &id)?;
        let current = history
            .last()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "dependency TASK missing"))?;
        active.insert(id.clone());
        pending.push(Visit::Leave(id.clone()));
        pending.extend(
            current
                .specification
                .dependencies
                .iter()
                .cloned()
                .map(Visit::Enter),
        );
        histories.insert(id, history);
    }
    Ok(histories)
}

/// An individual conclusion cites only prerequisites that its evidence uses.
/// Mere lifecycle versions are harmless; changes in reviewed specification,
/// explicit reconfirmation or invalid prerequisite results require new evidence.
pub(super) fn dependency_evidence(
    store: &impl RecordStore,
    task: &TaskRecord,
    references: &[RecordRef],
    review: &mut ReviewedDependencies,
    writing: bool,
) -> Result<bool, WorkError> {
    if references.is_empty() {
        return Ok(true);
    }
    let histories = dependency_histories(store, task)?;
    // Membership itself depends on the exact currently observed graph.
    for history in histories.values() {
        if let Some(current) = history.last() {
            review
                .records
                .push(only(RecordKind::Task, &current.id, Some(current.version)));
        }
    }
    check_record_refs(
        references,
        RecordKind::Task,
        false,
        "invalid or duplicate prerequisite evidence",
    )?;
    let mut valid = true;
    for reference in references {
        let Some(history) = histories.get(&reference.id) else {
            if writing {
                return Err(WorkError::new(
                    Reason::RuleViolation,
                    "evidence is not a hard prerequisite of this TASK",
                ));
            }
            valid = false;
            continue;
        };
        let pinned = history
            .get((reference.version as usize).wrapping_sub(1))
            .ok_or_else(|| {
                WorkError::new(Reason::NotFound, "reviewed prerequisite version missing")
            })?;
        let current = history
            .last()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "dependency TASK missing"))?;
        let changed = history.windows(2).any(|pair| {
            pair[1].version > reference.version
                && (pair[0].specification != pair[1].specification
                    || pair[1].status == TaskStatus::Retired
                    || pair[1].revision.as_ref().is_some_and(|revision| {
                        !revision.affected_criteria.is_empty()
                            || !revision.reconfirm_requirements.is_empty()
                    }))
        });
        let owner = CollectionScope::TaskAcceptanceForTask {
            task_id: reference.id.clone(),
        };
        let members = store.related_refs(&owner)?;
        let acceptance = acceptance_of_task(store, &reference.id)?;
        // Protect a newly created or changed acceptance against the write.
        if acceptance
            .as_ref()
            .map(|record| (record.id.clone(), record.version))
            != members.first().map(|item| (item.id.clone(), item.version))
            || members.len() > 1
        {
            return Err(WorkError::new(
                Reason::VersionConflict,
                "prerequisite Acceptance changed",
            ));
        }
        review.collections.push(CollectionPrecondition {
            scope: owner,
            expected: members,
        });
        let (states, upstream_review) = effective_criteria(store, history, acceptance.as_ref())?;
        append_review(review, upstream_review);
        valid &= pinned.status == TaskStatus::Completed
            && current.status == TaskStatus::Completed
            && !changed
            && states
                .iter()
                .all(|state| state.status == AcceptanceStatus::Passed);
        if valid {
            match prerequisite_conditions(store, current) {
                Ok(upstream_review) => append_review(review, upstream_review),
                Err(error) if error.reason == Reason::RuleViolation => valid = false,
                Err(error) => return Err(error),
            }
        }
    }
    Ok(valid)
}

/// A correction affecting a cited prerequisite is also evidence for the
/// conclusion that uses its result. A later upstream pass does not erase it.
pub(super) fn dependency_corrections(review: &ReviewedDependencies) -> Vec<RecordRef> {
    review
        .collections
        .iter()
        .filter(|condition| condition.scope.record_kind() == RecordKind::Correction)
        .flat_map(|condition| condition.expected.iter().cloned())
        .collect()
}

pub(super) fn effective_criteria(
    store: &impl RecordStore,
    history: &[TaskRecord],
    acceptance: Option<&TaskAcceptanceRecord>,
) -> Result<(Vec<CriterionState>, ReviewedDependencies), WorkError> {
    let task = history
        .last()
        .ok_or_else(|| WorkError::new(Reason::NotFound, "TASK history is empty"))?;
    let mut review = empty_review();
    let (changed, mut common) = task_basis(store, task, &mut review)?;
    if let Some(record) = acceptance {
        common.extend(observe(
            store,
            &mut review,
            RecordKind::TaskAcceptance,
            &record.id,
            record.version,
        )?);
    }
    observe_executions(store, &task.id, &mut review, &mut common)?;
    let mut states = states_at(history, task.version, acceptance);
    for state in &mut states {
        let conclusion = acceptance.and_then(|record| {
            record.conclusions.iter().rev().find(|item| {
                item.criterion_id == state.criterion_id && item.task_version <= task.version
            })
        });
        if let Some(conclusion) = conclusion {
            let mut corrections = common.clone();
            let mut dependency_review = empty_review();
            let dependency_valid = dependency_evidence(
                store,
                task,
                &conclusion.dependency_refs,
                &mut dependency_review,
                false,
            )?;
            corrections.extend(dependency_corrections(&dependency_review));
            append_review(&mut review, dependency_review);
            if changed
                || !dependency_valid
                || corrections
                    .iter()
                    .any(|item| !conclusion.correction_refs.contains(item))
            {
                state.status = AcceptanceStatus::NeedsReconfirm;
            }
        }
    }
    Ok((states, review))
}

/// Known individual failures cannot be hidden by an overall conclusion.
/// Unassessed non-deferred items may still be judged by direct overall evidence.
pub(super) fn overall_blocked(
    store: &impl RecordStore,
    acceptance: Option<&RequirementAcceptanceRecord>,
    histories: &[Vec<TaskRecord>],
    discussion_history: &[DiscussionRecord],
) -> Result<(bool, ReviewedDependencies), WorkError> {
    let discussion = discussion_history
        .last()
        .ok_or_else(|| WorkError::new(Reason::NotFound, "Discussion history is empty"))?;
    let deferred: BTreeSet<_> = discussion
        .current_state
        .decisions
        .iter()
        .flat_map(|item| item.deferred_requirement_ids.iter())
        .collect();
    let mut blocked = false;
    let mut review = empty_review();
    for requirement in &discussion.current_state.requirements {
        let scope = RequirementScope::Requirement {
            requirement_id: requirement.id.clone(),
        };
        let state = if let Some(record) = acceptance {
            let (state, evidence) =
                effective_requirement(store, record, histories, &scope, discussion_history)?;
            append_review(&mut review, evidence);
            state
        } else {
            RequirementState {
                verdict: None,
                needs_reconfirm: false,
            }
        };
        blocked |= state.verdict == Some(Verdict::Failed)
            || state.needs_reconfirm
            || (deferred.contains(&requirement.id) && state.verdict != Some(Verdict::Passed));
    }
    Ok((blocked, review))
}

pub(super) fn effective_requirement(
    store: &impl RecordStore,
    acceptance: &RequirementAcceptanceRecord,
    histories: &[Vec<TaskRecord>],
    scope: &RequirementScope,
    discussion_history: &[DiscussionRecord],
) -> Result<(RequirementState, ReviewedDependencies), WorkError> {
    let mut state =
        scoped_requirement_state(Some(acceptance), histories, scope, discussion_history);
    let mut review = empty_review();
    let Some(conclusion) = acceptance
        .conclusions
        .iter()
        .rev()
        .find(|item| &item.scope == scope)
    else {
        return Ok((state, review));
    };
    let Some(discussion) = discussion_history.last() else {
        return Err(WorkError::new(
            Reason::NotFound,
            "Discussion history is empty",
        ));
    };
    let mut corrections = observe(
        store,
        &mut review,
        RecordKind::Discussion,
        &discussion.id,
        discussion.version,
    )?;
    corrections.extend(observe(
        store,
        &mut review,
        RecordKind::RequirementAcceptance,
        &acceptance.id,
        acceptance.version,
    )?);
    for reference in &conclusion.task_refs {
        let history = task_history(store, &reference.id)?;
        let task = history
            .last()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "evidence TASK is missing"))?;
        corrections.extend(observe(
            store,
            &mut review,
            RecordKind::Task,
            &task.id,
            task.version,
        )?);
        if task.status == TaskStatus::Retired && task.version > reference.version {
            state.needs_reconfirm = true;
        }
        let (changed, related) = task_basis(store, task, &mut review)?;
        state.needs_reconfirm |= changed;
        corrections.extend(related);
        observe_executions(store, &task.id, &mut review, &mut corrections)?;
        if let Some(record) = super::acceptance_of_task(store, &task.id)? {
            corrections.extend(observe(
                store,
                &mut review,
                RecordKind::TaskAcceptance,
                &record.id,
                record.version,
            )?);
        }
    }
    state.needs_reconfirm |= corrections
        .iter()
        .any(|item| !conclusion.correction_refs.contains(item));
    if *scope == RequirementScope::Discussion && state.verdict == Some(Verdict::Passed) {
        let (blocked, evidence) =
            overall_blocked(store, Some(acceptance), histories, discussion_history)?;
        state.needs_reconfirm |= blocked;
        append_review(&mut review, evidence);
    }
    Ok((state, review))
}
