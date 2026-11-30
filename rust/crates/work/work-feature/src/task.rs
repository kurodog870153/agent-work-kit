//! Use cases over TASK, Execution/Attempt, the two Acceptance layers and the
//! traceability query that links them to Discussion and Source.

use std::collections::BTreeSet;

mod context;
mod plan;
pub use context::{
    PlanningContextView, PreviewContextView, RequirementContextView, TaskContextView,
    planning_context, preview_context, requirement_context, task_context,
};
mod validity;
pub use plan::{task_apply, task_plan, task_preview, task_preview_show};

use work_model::{
    CollectionPrecondition, CollectionScope, CorrectionRecord, CriterionState,
    EXECUTION_RECORD_SCHEMA, ExecutionRecord, ExecutionRecordRequest, ExecutionTrace,
    REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, Reason, RecordId, RecordKind, RecordRef,
    RequirementAcceptanceRecord, RequirementAcceptanceRecordRequest, RequirementItemState,
    RequirementScope, RequirementState, ReviewedDependencies, TASK_ACCEPTANCE_RECORD_SCHEMA,
    TASK_COMPLETE_SCHEMA, TaskAcceptanceRecord, TaskAcceptanceRecordRequest, TaskCompleteRequest,
    TaskRecord, TaskStatus, TaskTrace, WorkError,
};
use work_operations::{
    add_attempt, append_requirement_acceptance, append_task_acceptance, complete_task as complete,
    completion_blockers, criterion_states, new_execution, new_requirement_acceptance,
    new_task_acceptance,
};

use crate::port::{Precondition, RecordStore, StoredRecord};
use crate::usecase::{
    check_schema, corrections_for, latest, not_found, read_discussion, reference, require_sources,
};
use validity::{
    append_review, effective_criteria, effective_requirement, empty_review, task_basis,
};

fn mismatch() -> WorkError {
    WorkError::new(Reason::InvalidRecord, "record kind mismatch")
}

fn read_task(
    store: &impl RecordStore,
    id: &RecordId,
    version: u32,
) -> Result<TaskRecord, WorkError> {
    match store.read(RecordKind::Task, id, version)? {
        StoredRecord::Task(record) => Ok(record),
        _ => Err(mismatch()),
    }
}

fn read_execution(
    store: &impl RecordStore,
    id: &RecordId,
    version: u32,
) -> Result<ExecutionRecord, WorkError> {
    match store.read(RecordKind::Execution, id, version)? {
        StoredRecord::Execution(record) => Ok(record),
        _ => Err(mismatch()),
    }
}

fn read_task_acceptance(
    store: &impl RecordStore,
    id: &RecordId,
    version: u32,
) -> Result<TaskAcceptanceRecord, WorkError> {
    match store.read(RecordKind::TaskAcceptance, id, version)? {
        StoredRecord::TaskAcceptance(record) => Ok(record),
        _ => Err(mismatch()),
    }
}

fn read_requirement_acceptance(
    store: &impl RecordStore,
    id: &RecordId,
    version: u32,
) -> Result<RequirementAcceptanceRecord, WorkError> {
    match store.read(RecordKind::RequirementAcceptance, id, version)? {
        StoredRecord::RequirementAcceptance(record) => Ok(record),
        _ => Err(mismatch()),
    }
}

/// Newest version of every record of one kind, in identifier order.
fn latest_all(store: &impl RecordStore, kind: RecordKind) -> Result<Vec<StoredRecord>, WorkError> {
    store
        .ids(kind)?
        .iter()
        .map(|id| store.read(kind, id, latest(store, kind, id)?))
        .collect()
}

fn all_tasks(store: &impl RecordStore) -> Result<Vec<TaskRecord>, WorkError> {
    Ok(latest_all(store, RecordKind::Task)?
        .into_iter()
        .filter_map(|record| match record {
            StoredRecord::Task(task) => Some(task),
            _ => None,
        })
        .collect())
}

fn task_history(store: &impl RecordStore, id: &RecordId) -> Result<Vec<TaskRecord>, WorkError> {
    let newest = latest(store, RecordKind::Task, id)?;
    (1..=newest)
        .map(|version| read_task(store, id, version))
        .collect()
}

fn acceptance_of_task(
    store: &impl RecordStore,
    task_id: &RecordId,
) -> Result<Option<TaskAcceptanceRecord>, WorkError> {
    Ok(latest_all(store, RecordKind::TaskAcceptance)?
        .into_iter()
        .find_map(|record| match record {
            StoredRecord::TaskAcceptance(item) if &item.task_id == task_id => Some(item),
            _ => None,
        }))
}

fn acceptance_of_discussion(
    store: &impl RecordStore,
    discussion_id: &RecordId,
) -> Result<Option<RequirementAcceptanceRecord>, WorkError> {
    Ok(latest_all(store, RecordKind::RequirementAcceptance)?
        .into_iter()
        .find_map(|record| match record {
            StoredRecord::RequirementAcceptance(item) if &item.discussion_id == discussion_id => {
                Some(item)
            }
            _ => None,
        }))
}

fn executions_of(
    store: &impl RecordStore,
    task_id: &RecordId,
) -> Result<Vec<ExecutionRecord>, WorkError> {
    Ok(latest_all(store, RecordKind::Execution)?
        .into_iter()
        .filter_map(|record| match record {
            StoredRecord::Execution(item) if &item.task_id == task_id => Some(item),
            _ => None,
        })
        .collect())
}

fn only(kind: RecordKind, id: &RecordId, latest: Option<u32>) -> Precondition {
    Precondition {
        kind,
        id: id.clone(),
        latest,
    }
}

/// Criterion states of `version`, ignoring conclusions judged on later versions.
fn states_at(
    history: &[TaskRecord],
    version: u32,
    acceptance: Option<&TaskAcceptanceRecord>,
) -> Vec<CriterionState> {
    let end = (version as usize).min(history.len());
    let visible = acceptance.map(|record| {
        let mut record = record.clone();
        record
            .conclusions
            .retain(|item| item.task_version <= version);
        record
    });
    criterion_states(&history[..end], visible.as_ref())
}

/// Complete a TASK. Its required criteria must all hold a current passing
/// conclusion; nothing else (no Execution result, no Requirement) can stand in.
fn prerequisite_conditions(
    store: &impl RecordStore,
    task: &TaskRecord,
) -> Result<ReviewedDependencies, WorkError> {
    let mut pending = task.specification.dependencies.clone();
    let mut seen = BTreeSet::new();
    let mut conditions = empty_review();
    while let Some(id) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let version = latest(store, RecordKind::Task, &id)?;
        let history = task_history(store, &id)?;
        let upstream = history
            .last()
            .ok_or_else(|| not_found(RecordKind::Task, &id))?;
        let acceptance = acceptance_of_task(store, &id)?;
        let (states, review) = effective_criteria(store, &history, acceptance.as_ref())?;
        if upstream.status != TaskStatus::Completed || !completion_blockers(&states).is_empty() {
            return Err(WorkError::new(
                Reason::RuleViolation,
                format!("prerequisite {} is not currently accepted", id.as_str()),
            ));
        }
        conditions
            .records
            .push(only(RecordKind::Task, &id, Some(version)));
        append_review(&mut conditions, review);
        pending.extend(upstream.specification.dependencies.iter().cloned());
    }
    Ok(conditions)
}

pub fn complete_task(
    store: &impl RecordStore,
    request: TaskCompleteRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, TASK_COMPLETE_SCHEMA)?;
    let id = request.id;
    let newest = latest(store, RecordKind::Task, &id)?;
    let history = task_history(store, &id)?;
    let acceptance = acceptance_of_task(store, &id)?;
    let (states, mut review) = effective_criteria(store, &history, acceptance.as_ref())?;
    let next = StoredRecord::Task(complete(
        &history[history.len() - 1],
        request.expected_version,
        &states,
    )?);
    let mut preconditions = vec![only(RecordKind::Task, &id, Some(newest))];
    append_review(
        &mut review,
        prerequisite_conditions(store, &history[history.len() - 1])?,
    );
    if let Some(record) = &acceptance {
        preconditions.push(only(
            RecordKind::TaskAcceptance,
            &record.id,
            Some(record.version),
        ));
    }
    preconditions.extend(review.records);
    store.write_with_collections(&next, &preconditions, &review.collections)?;
    Ok(reference(&next))
}

pub struct TaskView {
    pub record: TaskRecord,
    pub latest_version: u32,
    pub criteria: Vec<CriterionState>,
    pub completable: bool,
    pub executions: Vec<RecordId>,
    pub acceptance: Option<RecordId>,
    pub corrections: Vec<CorrectionRecord>,
}

pub fn show_task(
    store: &impl RecordStore,
    id: &RecordId,
    version: Option<u32>,
) -> Result<TaskView, WorkError> {
    let newest = latest(store, RecordKind::Task, id)?;
    let shown = version.unwrap_or(newest);
    let history = task_history(store, id)?;
    let record = history
        .get((shown as usize).wrapping_sub(1))
        .cloned()
        .ok_or_else(|| not_found(RecordKind::Task, id))?;
    let acceptance = acceptance_of_task(store, id)?;
    let criteria = if shown == newest {
        effective_criteria(store, &history, acceptance.as_ref())?.0
    } else {
        states_at(&history, shown, acceptance.as_ref())
    };
    let completable = shown == newest
        && record.status == TaskStatus::Open
        && completion_blockers(&criteria).is_empty()
        && prerequisite_conditions(store, &record).is_ok();
    Ok(TaskView {
        record,
        latest_version: newest,
        criteria,
        completable,
        executions: executions_of(store, id)?
            .into_iter()
            .map(|item| item.id)
            .collect(),
        acceptance: acceptance.map(|item| item.id),
        corrections: corrections_for(store, RecordKind::Task, id)?,
    })
}

pub fn record_execution(
    store: &impl RecordStore,
    request: ExecutionRecordRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, EXECUTION_RECORD_SCHEMA)?;
    let task_newest = latest(store, RecordKind::Task, &request.task_id)?;
    let executed = read_task(store, &request.task_id, request.task_version)?;
    if executed.status != TaskStatus::Open {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "attempt must identify the actual open TASK version",
        ));
    }
    let actual_version = request.task_version;
    let mut preconditions = vec![only(RecordKind::Task, &request.task_id, Some(task_newest))];
    let mut review = empty_review();
    if actual_version == task_newest {
        if task_basis(store, &executed, &mut review)?.0 {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "referenced requirements changed; review and revise TASK first",
            ));
        }
        append_review(&mut review, prerequisite_conditions(store, &executed)?);
    }
    let record = match request.expected_version {
        None => {
            preconditions.push(only(RecordKind::Execution, &request.id, None));
            new_execution(request, actual_version)?
        }
        Some(expected) => {
            let newest = latest(store, RecordKind::Execution, &request.id)?;
            preconditions.push(only(RecordKind::Execution, &request.id, Some(newest)));
            let base = read_execution(store, &request.id, newest)?;
            add_attempt(&base, request, expected, actual_version)?
        }
    };
    let stored = StoredRecord::Execution(record);
    preconditions.extend(review.records);
    store.write_with_collections(&stored, &preconditions, &review.collections)?;
    Ok(reference(&stored))
}

pub fn show_execution(
    store: &impl RecordStore,
    id: &RecordId,
    version: Option<u32>,
) -> Result<(ExecutionRecord, u32, Vec<CorrectionRecord>), WorkError> {
    let newest = latest(store, RecordKind::Execution, id)?;
    let record = read_execution(store, id, version.unwrap_or(newest))?;
    Ok((
        record,
        newest,
        corrections_for(store, RecordKind::Execution, id)?,
    ))
}

fn evidence_preconditions(
    store: &impl RecordStore,
    source_ids: &[RecordId],
    corrections: &[RecordRef],
) -> Result<Vec<Precondition>, WorkError> {
    require_sources(store, source_ids)?;
    let mut conditions = Vec::new();
    let mut seen = BTreeSet::new();
    for item in corrections {
        if item.kind != RecordKind::Correction || !seen.insert(&item.id) {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "invalid or duplicate Correction evidence",
            ));
        }
        store.read(item.kind, &item.id, item.version)?;
        conditions.push(only(
            item.kind,
            &item.id,
            Some(latest(store, item.kind, &item.id)?),
        ));
    }
    Ok(conditions)
}

pub fn record_task_acceptance(
    store: &impl RecordStore,
    request: TaskAcceptanceRecordRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, TASK_ACCEPTANCE_RECORD_SCHEMA)?;
    let task_newest = latest(store, RecordKind::Task, &request.task_id)?;
    let task = read_task(store, &request.task_id, task_newest)?;
    if task.status == TaskStatus::Retired {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "retired TASK cannot be accepted",
        ));
    }
    let mut preconditions = vec![only(RecordKind::Task, &request.task_id, Some(task_newest))];
    for conclusion in &request.conclusions {
        preconditions.extend(evidence_preconditions(
            store,
            &conclusion.source_ids,
            &conclusion.correction_refs,
        )?);
    }
    let mut review = empty_review();
    let (changed, mut common) = task_basis(store, &task, &mut review)?;
    let owner = CollectionScope::TaskAcceptanceForTask {
        task_id: request.task_id.clone(),
    };
    let current_acceptances = store.related_refs(&owner)?;
    for item in &current_acceptances {
        common.extend(validity::observe(
            store,
            &mut review,
            item.kind,
            &item.id,
            item.version,
        )?);
    }
    review.collections.push(CollectionPrecondition {
        scope: owner,
        expected: current_acceptances,
    });
    validity::observe_executions(store, &request.task_id, &mut review, &mut common)?;
    for conclusion in &request.conclusions {
        let mut corrections = common.clone();
        validity::observe_sources(store, &mut review, &conclusion.source_ids, &mut corrections)?;
        let mut dependency_review = empty_review();
        let dependency_valid = validity::dependency_evidence(
            store,
            &task,
            &conclusion.dependency_refs,
            &mut dependency_review,
            true,
        )?;
        corrections.extend(validity::dependency_corrections(&dependency_review));
        append_review(&mut review, dependency_review);
        if conclusion.verdict == work_model::Verdict::Passed && (changed || !dependency_valid) {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "passing evidence requires current referenced requirements and prerequisite results",
            ));
        }
        if conclusion.verdict == work_model::Verdict::Passed
            && corrections
                .iter()
                .any(|item| !conclusion.correction_refs.contains(item))
        {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "passing evidence must account for relevant corrections",
            ));
        }
    }
    preconditions.extend(review.records);
    let mut collections = review.collections;
    let record = match request.expected_version {
        None => {
            if let Some(existing) = acceptance_of_task(store, &request.task_id)? {
                return Err(WorkError::new(
                    Reason::AlreadyExists,
                    format!(
                        "TASK {} already has acceptance {}; append with expected_version",
                        request.task_id.as_str(),
                        existing.id.as_str()
                    ),
                ));
            }
            collections.push(CollectionPrecondition {
                scope: CollectionScope::TaskAcceptanceForTask {
                    task_id: request.task_id.clone(),
                },
                expected: Vec::new(),
            });
            preconditions.push(only(RecordKind::TaskAcceptance, &request.id, None));
            new_task_acceptance(request, &task)?
        }
        Some(expected) => {
            let newest = latest(store, RecordKind::TaskAcceptance, &request.id)?;
            preconditions.push(only(RecordKind::TaskAcceptance, &request.id, Some(newest)));
            let base = read_task_acceptance(store, &request.id, newest)?;
            append_task_acceptance(&base, request, expected, &task)?
        }
    };
    let stored = StoredRecord::TaskAcceptance(record);
    store.write_with_collections(&stored, &preconditions, &collections)?;
    Ok(reference(&stored))
}

pub struct TaskAcceptanceView {
    pub record: TaskAcceptanceRecord,
    pub latest_version: u32,
    pub criteria: Vec<CriterionState>,
    pub corrections: Vec<CorrectionRecord>,
}

pub fn show_task_acceptance(
    store: &impl RecordStore,
    id: &RecordId,
    version: Option<u32>,
) -> Result<TaskAcceptanceView, WorkError> {
    let newest = latest(store, RecordKind::TaskAcceptance, id)?;
    let record = read_task_acceptance(store, id, version.unwrap_or(newest))?;
    let newest_record = read_task_acceptance(store, id, newest)?;
    let history = task_history(store, &record.task_id)?;
    Ok(TaskAcceptanceView {
        criteria: effective_criteria(store, &history, Some(&newest_record))?.0,
        latest_version: newest,
        corrections: corrections_for(store, RecordKind::TaskAcceptance, id)?,
        record,
    })
}

fn check_task_refs(
    store: &impl RecordStore,
    request: &RequirementAcceptanceRecordRequest,
) -> Result<Vec<Precondition>, WorkError> {
    let mut preconditions = Vec::new();
    for item in &request.task_refs {
        if item.kind != RecordKind::Task {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "task_refs may only reference TASK versions",
            ));
        }
        let newest = latest(store, RecordKind::Task, &item.id)?;
        if item.version == 0 || item.version > newest {
            return Err(WorkError::new(
                Reason::NotFound,
                format!("task {} has no version {}", item.id.as_str(), item.version),
            ));
        }
        if !read_task(store, &item.id, item.version)?
            .specification
            .discussion_refs
            .iter()
            .any(|reference| {
                reference.id == request.discussion_id
                    && match &request.scope {
                        RequirementScope::Discussion => true,
                        RequirementScope::Requirement { requirement_id } => {
                            reference.requirements.contains(requirement_id)
                        }
                    }
            })
        {
            return Err(WorkError::new(
                Reason::RuleViolation,
                format!(
                    "task {} is not linked to Discussion {}",
                    item.id.as_str(),
                    request.discussion_id.as_str()
                ),
            ));
        }
        preconditions.push(only(RecordKind::Task, &item.id, Some(newest)));
    }
    let mut seen = BTreeSet::new();
    preconditions.retain(|item| seen.insert(item.id.clone()));
    Ok(preconditions)
}

pub fn record_requirement_acceptance(
    store: &impl RecordStore,
    request: RequirementAcceptanceRecordRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA)?;
    let discussion_newest = latest(store, RecordKind::Discussion, &request.discussion_id)?;
    let reviewed = read_discussion(store, &request.discussion_id, request.discussion_version)?;
    if let RequirementScope::Requirement { requirement_id } = &request.scope
        && !reviewed
            .current_state
            .requirements
            .iter()
            .any(|item| &item.id == requirement_id)
    {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "unknown requirement in the reviewed Discussion",
        ));
    }
    let actual_version = request.discussion_version;
    let mut preconditions = vec![only(
        RecordKind::Discussion,
        &request.discussion_id,
        Some(discussion_newest),
    )];
    preconditions.extend(check_task_refs(store, &request)?);
    preconditions.extend(evidence_preconditions(
        store,
        &request.source_ids,
        &request.correction_refs,
    )?);
    let mut review = empty_review();
    let mut corrections = validity::observe(
        store,
        &mut review,
        RecordKind::Discussion,
        &request.discussion_id,
        discussion_newest,
    )?;
    validity::observe_sources(store, &mut review, &reviewed.source_ids, &mut corrections)?;
    validity::observe_sources(store, &mut review, &request.source_ids, &mut corrections)?;
    let owner = CollectionScope::RequirementAcceptanceForDiscussion {
        discussion_id: request.discussion_id.clone(),
    };
    let existing_acceptance = store.related_refs(&owner)?;
    for item in &existing_acceptance {
        corrections.extend(validity::observe(
            store,
            &mut review,
            item.kind,
            &item.id,
            item.version,
        )?);
    }
    review.collections.push(CollectionPrecondition {
        scope: owner,
        expected: existing_acceptance,
    });
    for reference in &request.task_refs {
        let task = read_task(
            store,
            &reference.id,
            latest(store, RecordKind::Task, &reference.id)?,
        )?;
        let (_, related) = task_basis(store, &task, &mut review)?;
        corrections.extend(related);
        validity::observe_executions(store, &task.id, &mut review, &mut corrections)?;
        let scope = CollectionScope::TaskAcceptanceForTask {
            task_id: task.id.clone(),
        };
        let members = store.related_refs(&scope)?;
        for item in &members {
            corrections.extend(validity::observe(
                store,
                &mut review,
                item.kind,
                &item.id,
                item.version,
            )?);
        }
        review.collections.push(CollectionPrecondition {
            scope,
            expected: members,
        });
    }
    if request.verdict == work_model::Verdict::Passed
        && corrections
            .iter()
            .any(|item| !request.correction_refs.contains(item))
    {
        return Err(WorkError::new(
            Reason::RuleViolation,
            "passing evidence must account for relevant corrections",
        ));
    }
    if request.scope == RequirementScope::Discussion
        && request.verdict == work_model::Verdict::Passed
        && actual_version == discussion_newest
    {
        let acceptance = acceptance_of_discussion(store, &request.discussion_id)?;
        let scope = CollectionScope::TasksForDiscussion {
            discussion_id: request.discussion_id.clone(),
        };
        let members = store.related_refs(&scope)?;
        let mut ids: BTreeSet<_> = members.iter().map(|item| item.id.clone()).collect();
        if let Some(record) = &acceptance {
            for conclusion in &record.conclusions {
                ids.extend(conclusion.task_refs.iter().map(|item| item.id.clone()));
            }
        }
        let histories = ids
            .iter()
            .map(|id| task_history(store, id))
            .collect::<Result<Vec<_>, _>>()?;
        for history in &histories {
            if let Some(task) = history.last() {
                review
                    .records
                    .push(only(RecordKind::Task, &task.id, Some(task.version)));
            }
        }
        review.collections.push(CollectionPrecondition {
            scope,
            expected: members,
        });
        let history = (1..=discussion_newest)
            .map(|version| read_discussion(store, &request.discussion_id, version))
            .collect::<Result<Vec<_>, _>>()?;
        let (blocked, evidence) =
            validity::overall_blocked(store, acceptance.as_ref(), &histories, &history)?;
        if blocked {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "known failed, stale or deferred requirements must be resolved before overall acceptance",
            ));
        }
        append_review(&mut review, evidence);
    }
    preconditions.extend(review.records);
    let mut collections = review.collections;
    let record = match request.expected_version {
        None => {
            if let Some(existing) = acceptance_of_discussion(store, &request.discussion_id)? {
                return Err(WorkError::new(
                    Reason::AlreadyExists,
                    format!(
                        "Discussion {} already has acceptance {}; append with expected_version",
                        request.discussion_id.as_str(),
                        existing.id.as_str()
                    ),
                ));
            }
            collections.push(CollectionPrecondition {
                scope: CollectionScope::RequirementAcceptanceForDiscussion {
                    discussion_id: request.discussion_id.clone(),
                },
                expected: Vec::new(),
            });
            preconditions.push(only(RecordKind::RequirementAcceptance, &request.id, None));
            new_requirement_acceptance(request, actual_version)?
        }
        Some(expected) => {
            let newest = latest(store, RecordKind::RequirementAcceptance, &request.id)?;
            preconditions.push(only(
                RecordKind::RequirementAcceptance,
                &request.id,
                Some(newest),
            ));
            let base = read_requirement_acceptance(store, &request.id, newest)?;
            append_requirement_acceptance(&base, request, expected, actual_version)?
        }
    };
    let stored = StoredRecord::RequirementAcceptance(record);
    store.write_with_collections(&stored, &preconditions, &collections)?;
    Ok(reference(&stored))
}

pub struct RequirementAcceptanceView {
    pub record: RequirementAcceptanceRecord,
    pub latest_version: u32,
    pub state: RequirementState,
    pub requirements: Vec<RequirementItemState>,
    pub corrections: Vec<CorrectionRecord>,
}

pub fn show_requirement_acceptance(
    store: &impl RecordStore,
    id: &RecordId,
    version: Option<u32>,
) -> Result<RequirementAcceptanceView, WorkError> {
    let newest = latest(store, RecordKind::RequirementAcceptance, id)?;
    let record = read_requirement_acceptance(store, id, version.unwrap_or(newest))?;
    let newest_record = read_requirement_acceptance(store, id, newest)?;
    let mut histories = Vec::new();
    let mut task_ids = BTreeSet::new();
    for task in all_tasks(store)? {
        if task.references_discussion(&newest_record.discussion_id) {
            task_ids.insert(task.id);
        }
    }
    for conclusion in &newest_record.conclusions {
        task_ids.extend(conclusion.task_refs.iter().map(|item| item.id.clone()));
    }
    for id in task_ids {
        histories.push(task_history(store, &id)?);
    }
    let discussion_latest = latest(store, RecordKind::Discussion, &newest_record.discussion_id)?;
    let discussion_history = (1..=discussion_latest)
        .map(|version| read_discussion(store, &newest_record.discussion_id, version))
        .collect::<Result<Vec<_>, _>>()?;
    let requirements = discussion_history
        .last()
        .into_iter()
        .flat_map(|discussion| discussion.current_state.requirements.iter())
        .map(|item| -> Result<RequirementItemState, WorkError> {
            Ok(RequirementItemState {
                requirement_id: item.id.clone(),
                state: effective_requirement(
                    store,
                    &newest_record,
                    &histories,
                    &RequirementScope::Requirement {
                        requirement_id: item.id.clone(),
                    },
                    &discussion_history,
                )?
                .0,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RequirementAcceptanceView {
        state: effective_requirement(
            store,
            &newest_record,
            &histories,
            &RequirementScope::Discussion,
            &discussion_history,
        )?
        .0,
        requirements,
        latest_version: newest,
        corrections: corrections_for(store, RecordKind::RequirementAcceptance, id)?,
        record,
    })
}

fn sorted(set: BTreeSet<RecordId>) -> Vec<RecordId> {
    set.into_iter().collect()
}

/// Links around one record: Source → Discussion → TASK → Execution →
/// Acceptance, derived only from stored records.
/// Internal trace result; the public JSON envelope is assembled by Flow.
pub struct TraceView {
    pub root: RecordRef,
    pub sources: Vec<RecordId>,
    pub discussions: Vec<RecordId>,
    pub tasks: Vec<TaskTrace>,
    pub requirement_acceptances: Vec<RecordId>,
}

pub fn trace(
    store: &impl RecordStore,
    kind: RecordKind,
    id: &RecordId,
) -> Result<TraceView, WorkError> {
    let newest = latest(store, kind, id)?;
    let tasks = all_tasks(store)?;
    let mut discussions = BTreeSet::new();
    let mut sources = BTreeSet::new();
    let mut linked: Vec<&TaskRecord> = Vec::new();
    let discussion_sources = |discussion: &RecordId| -> Result<Vec<RecordId>, WorkError> {
        let newest = latest(store, RecordKind::Discussion, discussion)?;
        Ok(read_discussion(store, discussion, newest)?.source_ids)
    };

    // Resolve the record to a TASK, a Discussion or a Source anchor.
    let (anchor_kind, anchor_id) = match kind {
        RecordKind::Execution => (RecordKind::Task, read_execution(store, id, newest)?.task_id),
        RecordKind::TaskAcceptance => (
            RecordKind::Task,
            read_task_acceptance(store, id, newest)?.task_id,
        ),
        RecordKind::RequirementAcceptance => (
            RecordKind::Discussion,
            read_requirement_acceptance(store, id, newest)?.discussion_id,
        ),
        RecordKind::Correction => {
            return Err(WorkError::new(
                Reason::InvalidRequest,
                "trace starts from a Source, Discussion, TASK, Execution or Acceptance",
            ));
        }
        other => (other, id.clone()),
    };

    match anchor_kind {
        RecordKind::Task => {
            let task = tasks
                .iter()
                .find(|item| item.id == anchor_id)
                .ok_or_else(|| not_found(RecordKind::Task, &anchor_id))?;
            linked.push(task);
        }
        RecordKind::Discussion => {
            discussions.insert(anchor_id.clone());
            linked.extend(
                tasks
                    .iter()
                    .filter(|item| item.references_discussion(&anchor_id)),
            );
        }
        _ => {
            sources.insert(anchor_id.clone());
            for discussion in latest_all(store, RecordKind::Discussion)? {
                if let StoredRecord::Discussion(item) = discussion
                    && item.source_ids.contains(&anchor_id)
                {
                    discussions.insert(item.id);
                }
            }
            linked.extend(tasks.iter().filter(|item| {
                item.specification.source_ids.contains(&anchor_id)
                    || item
                        .specification
                        .discussion_refs
                        .iter()
                        .any(|d| discussions.contains(&d.id))
            }));
        }
    }
    for task in &linked {
        discussions.extend(task.discussion_ids());
        sources.extend(task.specification.source_ids.iter().cloned());
    }
    for discussion in discussions.clone() {
        sources.extend(discussion_sources(&discussion)?);
    }

    let mut task_traces = Vec::new();
    for task in &linked {
        let history = task_history(store, &task.id)?;
        let acceptance = acceptance_of_task(store, &task.id)?;
        task_traces.push(TaskTrace {
            id: task.id.clone(),
            version: task.version,
            status: task.status,
            discussions: task.discussion_ids(),
            sources: task.specification.source_ids.clone(),
            executions: executions_of(store, &task.id)?
                .into_iter()
                .map(|item| ExecutionTrace {
                    id: item.id,
                    attempts: item.attempts.len(),
                })
                .collect(),
            criteria: states_at(&history, task.version, acceptance.as_ref()),
            acceptance: acceptance.map(|item| item.id),
        });
    }
    let mut requirement_acceptances = BTreeSet::new();
    for record in latest_all(store, RecordKind::RequirementAcceptance)? {
        if let StoredRecord::RequirementAcceptance(item) = record
            && discussions.contains(&item.discussion_id)
        {
            requirement_acceptances.insert(item.id);
        }
    }
    Ok(TraceView {
        root: RecordRef {
            kind,
            id: id.clone(),
            version: newest,
        },
        sources: sorted(sources),
        discussions: sorted(discussions),
        tasks: task_traces,
        requirement_acceptances: sorted(requirement_acceptances),
    })
}

#[cfg(test)]
mod tests;
