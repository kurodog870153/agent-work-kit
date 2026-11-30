//! Stage-specific read-only projections over shared validity and record readers.
use std::collections::{BTreeMap, BTreeSet};

use work_model::{
    CandidateContext, CollectionScope, CorrectionRecord, CriterionState, CurrentState,
    DependencyContext, DiscussionRef, ExecutionContext, PLANNING_CONTEXT_SCHEMA,
    PlanningContextRequest, PlanningScope, PlanningTask, Reason, RecordId, RecordKind, RecordRef,
    RequirementConclusion, RequirementCoverage, RequirementItemState, RequirementScope,
    RequirementState, Resolution, ResolutionContext, ResolutionEvidence, ResolvedDiscussion,
    ReviewedDependencies, TaskConclusion, TaskFieldBefore, TaskPlanItem, TaskPreviewEnvelope,
    TaskRecord, TaskSpecification, TaskStatus, WorkError,
};
use work_operations::completion_blockers;

use super::validity::{changes_since, direct_change, effective_criteria, effective_requirement};
use super::{
    acceptance_of_discussion, acceptance_of_task, executions_of, prerequisite_conditions,
    read_requirement_acceptance, read_task, show_requirement_acceptance, show_task, task_history,
    task_preview_show,
};
use crate::port::{RecordStore, StoredRecord};
use crate::usecase::{check_schema, corrections_for, latest, read_discussion};

/// Internal projections; Flow owns assembly of the public response schemas.
pub struct TaskContextView {
    pub task: TaskRecord,
    pub discussions: Vec<ResolvedDiscussion>,
    pub criteria: Vec<CriterionState>,
    pub conclusions: Vec<TaskConclusion>,
    pub dependencies: Vec<DependencyContext>,
    pub executions: Vec<ExecutionContext>,
    pub corrections: Vec<CorrectionRecord>,
    pub execution_blockers: Vec<String>,
    pub completion_blockers: Vec<String>,
    pub completable: bool,
}

pub struct RequirementContextView {
    pub discussion: RecordRef,
    pub current_state: CurrentState,
    pub source_ids: Vec<RecordId>,
    pub acceptance: Option<RecordRef>,
    pub overall: RequirementState,
    pub requirements: Vec<RequirementItemState>,
    pub conclusions: Vec<RequirementConclusion>,
    pub corrections: Vec<CorrectionRecord>,
}

pub struct PlanningContextView {
    pub discussions: Vec<RequirementContextView>,
    pub tasks: Vec<PlanningTask>,
    pub working_preview: Option<TaskPreviewEnvelope>,
}

pub struct PreviewContextView {
    pub envelope: TaskPreviewEnvelope,
    pub candidates: Vec<CandidateContext>,
    pub resolutions: Vec<ResolutionContext>,
    pub corrections: Vec<CorrectionRecord>,
    pub consistent: bool,
    pub conflict: Option<String>,
}

fn reference(kind: RecordKind, id: &RecordId, version: u32) -> RecordRef {
    RecordRef {
        kind,
        id: id.clone(),
        version,
    }
}

fn correction_records(
    store: &impl RecordStore,
    review: &ReviewedDependencies,
) -> Result<Vec<CorrectionRecord>, WorkError> {
    let mut records = BTreeMap::new();
    for condition in &review.collections {
        if condition.scope.record_kind() != RecordKind::Correction {
            continue;
        }
        for item in &condition.expected {
            if let StoredRecord::Correction(record) =
                store.read(item.kind, &item.id, item.version)?
            {
                records.insert(record.id.clone(), record);
            }
        }
    }
    Ok(records.into_values().collect())
}

fn resolve_discussion(
    store: &impl RecordStore,
    reference: &DiscussionRef,
) -> Result<ResolvedDiscussion, WorkError> {
    let pinned = read_discussion(store, &reference.id, reference.version)?;
    let latest_version = latest(store, RecordKind::Discussion, &reference.id)?;
    let changes = changes_since(store, &pinned, latest_version)?;
    let (direct_changes, other_changes) = changes
        .into_iter()
        .partition(|target| direct_change(reference, target));
    let state = pinned.current_state;
    Ok(ResolvedDiscussion {
        reference: reference.clone(),
        goal: state.goal,
        requirements: state
            .requirements
            .into_iter()
            .filter(|item| reference.requirements.contains(&item.id))
            .collect(),
        constraints: state
            .constraints
            .into_iter()
            .filter(|item| reference.constraints.contains(&item.id))
            .collect(),
        decisions: state
            .decisions
            .into_iter()
            .filter(|item| reference.decisions.contains(&item.id))
            .collect(),
        source_ids: pinned.source_ids,
        latest_version,
        direct_changes,
        other_changes,
        corrections: corrections_for(store, RecordKind::Discussion, &reference.id)?,
    })
}

fn resolve_specification(
    store: &impl RecordStore,
    spec: &TaskSpecification,
) -> Result<Vec<ResolvedDiscussion>, WorkError> {
    spec.discussion_refs
        .iter()
        .map(|reference| resolve_discussion(store, reference))
        .collect()
}

pub fn task_context(store: &impl RecordStore, id: &RecordId) -> Result<TaskContextView, WorkError> {
    let view = show_task(store, id, None)?;
    let history = task_history(store, id)?;
    let acceptance = acceptance_of_task(store, id)?;
    let (criteria, mut review) = effective_criteria(store, &history, acceptance.as_ref())?;
    let mut conclusions = Vec::new();
    if let Some(record) = &acceptance {
        for criterion in &view.record.specification.criteria {
            if let Some(item) = record
                .conclusions
                .iter()
                .rev()
                .find(|item| item.criterion_id == criterion.id)
            {
                conclusions.push(item.clone());
            }
        }
    }
    let mut dependencies = Vec::new();
    for (id, history) in super::validity::dependency_histories(store, &view.record)? {
        let task = history
            .last()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "dependency TASK missing"))?;
        let acceptance = acceptance_of_task(store, &id)?;
        let (criteria, dependency_review) =
            effective_criteria(store, &history, acceptance.as_ref())?;
        super::validity::append_review(&mut review, dependency_review);
        let available = task.status == TaskStatus::Completed
            && completion_blockers(&criteria).is_empty()
            && prerequisite_conditions(store, task).is_ok();
        dependencies.push(DependencyContext {
            reference: reference(RecordKind::Task, &id, task.version),
            direct: view.record.specification.dependencies.contains(&id),
            status: task.status,
            criteria,
            available,
        });
    }
    let executions = executions_of(store, id)?
        .into_iter()
        .map(|record| ExecutionContext {
            reference: reference(RecordKind::Execution, &record.id, record.version),
            attempts: record.attempts.len(),
            latest_attempt: record.attempts.last().cloned(),
        })
        .collect();
    let discussions = resolve_specification(store, &view.record.specification)?;
    let mut execution_blockers = Vec::new();
    if view.record.status != TaskStatus::Open {
        execution_blockers.push("TASK is not open".to_owned());
    }
    for discussion in &discussions {
        if !discussion.direct_changes.is_empty() {
            execution_blockers.push(format!(
                "referenced Discussion {} changed",
                discussion.reference.id.as_str()
            ));
        }
    }
    for dependency in &dependencies {
        if !dependency.available {
            execution_blockers.push(format!(
                "prerequisite {} is not currently accepted",
                dependency.reference.id.as_str()
            ));
        }
    }
    let mut completion_blockers = completion_blockers(&criteria);
    completion_blockers.extend(execution_blockers.iter().cloned());
    Ok(TaskContextView {
        discussions,
        task: view.record,
        criteria,
        conclusions,
        dependencies,
        executions,
        corrections: correction_records(store, &review)?,
        execution_blockers,
        completion_blockers,
        completable: view.completable,
    })
}

pub fn requirement_context(
    store: &impl RecordStore,
    id: &RecordId,
) -> Result<RequirementContextView, WorkError> {
    let version = latest(store, RecordKind::Discussion, id)?;
    let discussion = read_discussion(store, id, version)?;
    let acceptance = acceptance_of_discussion(store, id)?;
    let empty = || RequirementState {
        verdict: None,
        needs_reconfirm: false,
    };
    let mut corrections: BTreeMap<_, _> = corrections_for(store, RecordKind::Discussion, id)?
        .into_iter()
        .map(|record| (record.id.clone(), record))
        .collect();
    for source in &discussion.source_ids {
        for correction in corrections_for(store, RecordKind::Source, source)? {
            corrections.insert(correction.id.clone(), correction);
        }
    }
    let (overall, requirements, conclusions) = if let Some(record) = &acceptance {
        let view = show_requirement_acceptance(store, &record.id, None)?;
        let history = (1..=version)
            .map(|version| read_discussion(store, id, version))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ids: BTreeSet<_> = store
            .related_refs(&CollectionScope::TasksForDiscussion {
                discussion_id: id.clone(),
            })?
            .into_iter()
            .map(|item| item.id)
            .collect();
        for item in &record.conclusions {
            ids.extend(item.task_refs.iter().map(|item| item.id.clone()));
        }
        let tasks = ids
            .iter()
            .map(|id| task_history(store, id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut scopes = BTreeSet::new();
        let mut conclusions = Vec::new();
        for item in record.conclusions.iter().rev() {
            let active = match &item.scope {
                RequirementScope::Discussion => true,
                RequirementScope::Requirement { requirement_id } => discussion
                    .current_state
                    .requirements
                    .iter()
                    .any(|requirement| &requirement.id == requirement_id),
            };
            if active && scopes.insert(item.scope.clone()) {
                let (_, review) =
                    effective_requirement(store, record, &tasks, &item.scope, &history)?;
                for correction in correction_records(store, &review)? {
                    corrections.insert(correction.id.clone(), correction);
                }
                conclusions.push(item.clone());
            }
        }
        (view.state, view.requirements, conclusions)
    } else {
        (
            empty(),
            discussion
                .current_state
                .requirements
                .iter()
                .map(|item| RequirementItemState {
                    requirement_id: item.id.clone(),
                    state: empty(),
                })
                .collect(),
            Vec::new(),
        )
    };
    Ok(RequirementContextView {
        discussion: reference(RecordKind::Discussion, id, version),
        current_state: discussion.current_state,
        source_ids: discussion.source_ids,
        acceptance: acceptance.map(|record| {
            reference(
                RecordKind::RequirementAcceptance,
                &record.id,
                record.version,
            )
        }),
        overall,
        requirements,
        conclusions,
        corrections: corrections.into_values().collect(),
    })
}

pub fn planning_context(
    store: &impl RecordStore,
    request: PlanningContextRequest,
) -> Result<PlanningContextView, WorkError> {
    check_schema(&request.schema, PLANNING_CONTEXT_SCHEMA)?;
    let mut discussions = Vec::new();
    let mut task_ids = BTreeSet::new();
    let mut selected_scopes = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for scope in request.discussion_refs {
        if !seen.insert(scope.id.clone()) {
            return Err(WorkError::new(
                Reason::RuleViolation,
                "duplicate planning Discussion",
            ));
        }
        let mut context = requirement_context(store, &scope.id)?;
        if context.discussion.version != scope.version {
            return Err(WorkError::new(
                Reason::VersionConflict,
                "planning Context must identify the current reviewed Discussion",
            ));
        }
        let whole = scope.scope == PlanningScope::All;
        let selected: BTreeSet<_> = match scope.scope {
            PlanningScope::All => context
                .current_state
                .requirements
                .iter()
                .map(|item| item.id.clone())
                .collect(),
            PlanningScope::Requirements { requirement_ids } => {
                let ids: BTreeSet<_> = requirement_ids.iter().cloned().collect();
                if ids.len() != requirement_ids.len()
                    || ids.iter().any(|id| {
                        !context
                            .current_state
                            .requirements
                            .iter()
                            .any(|item| &item.id == id)
                    })
                {
                    return Err(WorkError::new(
                        Reason::RuleViolation,
                        "invalid planning scope",
                    ));
                }
                ids
            }
        };
        context
            .current_state
            .requirements
            .retain(|item| selected.contains(&item.id));
        context
            .requirements
            .retain(|item| selected.contains(&item.requirement_id));
        context.conclusions.retain(|item| match &item.scope {
            RequirementScope::Discussion => true,
            RequirementScope::Requirement { requirement_id } => selected.contains(requirement_id),
        });
        for item in store.related_refs(&CollectionScope::TasksForDiscussion {
            discussion_id: scope.id.clone(),
        })? {
            let task = read_task(store, &item.id, item.version)?;
            if task.specification.discussion_refs.iter().any(|reference| {
                reference.id == scope.id
                    && (whole
                        || reference
                            .requirements
                            .iter()
                            .any(|id| selected.contains(id)))
            }) {
                task_ids.insert(item.id);
            }
        }
        selected_scopes.insert(scope.id, (scope.version, selected));
        discussions.push(context);
    }
    let mut tasks = Vec::new();
    for id in task_ids {
        let view = show_task(store, &id, None)?;
        let mut coverage = Vec::new();
        for pinned in &view.record.specification.discussion_refs {
            if let Some((version, selected)) = selected_scopes.get(&pinned.id)
                && super::validity::covers_reference(store, &view.record, pinned, *version)?
            {
                let requirement_ids: Vec<_> = pinned
                    .requirements
                    .iter()
                    .filter(|id| selected.contains(*id))
                    .cloned()
                    .collect();
                if !requirement_ids.is_empty() {
                    coverage.push(RequirementCoverage {
                        discussion: reference(RecordKind::Discussion, &pinned.id, *version),
                        requirement_ids,
                    });
                }
            }
        }
        let history = task_history(store, &id)?;
        let acceptance = acceptance_of_task(store, &id)?;
        let (_, review) = effective_criteria(store, &history, acceptance.as_ref())?;
        tasks.push(PlanningTask {
            reference: reference(RecordKind::Task, &id, view.record.version),
            status: view.record.status,
            specification: view.record.specification,
            criteria: view.criteria,
            coverage,
            corrections: correction_records(store, &review)?,
        });
    }
    let working_preview = match request.preview_id {
        Some(id) => store.read_preview(&id)?,
        None => None,
    };
    Ok(PlanningContextView {
        discussions,
        tasks,
        working_preview,
    })
}

fn changed_values(before: &TaskRecord, after: &TaskRecord) -> Vec<TaskFieldBefore> {
    let mut changes = Vec::new();
    macro_rules! field {
        ($name:ident, $variant:ident) => {
            if before.specification.$name != after.specification.$name {
                changes.push(TaskFieldBefore::$variant(
                    before.specification.$name.clone(),
                ));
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
    field!(source_ids, SourceIds);
    if before.status != after.status {
        changes.push(TaskFieldBefore::Status(before.status));
    }
    if before.revision != after.revision {
        changes.push(TaskFieldBefore::Revision(before.revision.clone()));
    }
    if before.retirement != after.retirement {
        changes.push(TaskFieldBefore::Retirement(before.retirement.clone()));
    }
    changes
}

fn resolve_resolution(
    store: &impl RecordStore,
    resolution: &work_model::RequirementResolution,
) -> Result<ResolutionContext, WorkError> {
    let reference = &resolution.discussion_ref;
    let discussion = read_discussion(store, &reference.id, reference.version)?;
    let requirement = discussion
        .current_state
        .requirements
        .into_iter()
        .find(|item| item.id == resolution.requirement_id)
        .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "resolution requirement missing"))?;
    let evidence = match &resolution.resolution {
        Resolution::Deferred { decision_id } => ResolutionEvidence::Deferred(
            discussion
                .current_state
                .decisions
                .into_iter()
                .find(|item| &item.id == decision_id)
                .ok_or_else(|| {
                    WorkError::new(Reason::InvalidRecord, "resolution decision missing")
                })?,
        ),
        Resolution::AlreadySatisfied { acceptance_ref } => {
            let acceptance =
                read_requirement_acceptance(store, &acceptance_ref.id, acceptance_ref.version)?;
            let scope = RequirementScope::Requirement {
                requirement_id: resolution.requirement_id.clone(),
            };
            if acceptance.discussion_id != reference.id {
                return Err(WorkError::new(
                    Reason::InvalidRecord,
                    "resolution belongs to another Discussion",
                ));
            }
            ResolutionEvidence::AlreadySatisfied(
                acceptance
                    .conclusions
                    .into_iter()
                    .rev()
                    .find(|item| item.scope == scope)
                    .ok_or_else(|| {
                        WorkError::new(Reason::InvalidRecord, "resolution conclusion missing")
                    })?,
            )
        }
    };
    Ok(ResolutionContext {
        discussion: reference.clone(),
        requirement,
        evidence,
    })
}

pub fn preview_context(
    store: &impl RecordStore,
    id: &RecordId,
) -> Result<PreviewContextView, WorkError> {
    let envelope = task_preview_show(store, id)?;
    let mut candidates = Vec::new();
    for item in &envelope.preview.tasks {
        let before = item
            .before()
            .map(|version| reference(RecordKind::Task, item.id(), version));
        let record = match item {
            TaskPlanItem::Keep { task_ref } => read_task(store, &task_ref.id, task_ref.version)?,
            _ => item
                .candidate()
                .cloned()
                .ok_or_else(|| WorkError::new(Reason::InvalidRecord, "missing candidate"))?,
        };
        let changes = if let Some(reference) = &before {
            changed_values(
                &read_task(store, &reference.id, reference.version)?,
                &record,
            )
        } else {
            Vec::new()
        };
        candidates.push(CandidateContext {
            task_id: item.id().clone(),
            before,
            changes,
            discussions: resolve_specification(store, &record.specification)?,
            kept_task: matches!(item, TaskPlanItem::Keep { .. }).then_some(record),
        });
    }
    let conflict = super::plan::check_plan(store, &envelope)
        .err()
        .map(|error| error.message);
    let resolutions = envelope
        .preview
        .requirement_resolutions
        .iter()
        .map(|item| resolve_resolution(store, item))
        .collect::<Result<Vec<_>, _>>()?;
    let mut corrections = BTreeMap::new();
    // Include corrections currently affecting reviewed subjects, even when
    // added after approval. The immutable envelope is not changed.
    for condition in &envelope.preview.reviewed_dependencies.collections {
        if let CollectionScope::CorrectionsForRecord {
            target_kind,
            target_id,
        } = &condition.scope
        {
            for correction in corrections_for(store, *target_kind, target_id)? {
                corrections.insert(correction.id.clone(), correction);
            }
        }
    }
    Ok(PreviewContextView {
        envelope,
        candidates,
        resolutions,
        corrections: corrections.into_values().collect(),
        consistent: conflict.is_none(),
        conflict,
    })
}
