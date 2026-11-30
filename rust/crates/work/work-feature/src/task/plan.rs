//! Canonical planning, review and resumable one-record-at-a-time publication.
//! The store only protects exact dependencies; planning policy stays in Feature.

use std::collections::{BTreeMap, BTreeSet};

use work_model::{
    CollectionPrecondition, CollectionScope, DiscussionRef, PlanningScope, Reason, RecordId,
    RecordKind, RecordRef, RequirementScope, Resolution, ReviewedDependencies, TASK_APPLY_SCHEMA,
    TASK_CREATE_SCHEMA, TASK_PLAN_SCHEMA, TASK_PREVIEW_SCHEMA, TASK_RETIRE_SCHEMA,
    TASK_REVISE_SCHEMA, TaskApplyRequest, TaskDraft, TaskPlanItem, TaskPlanRequest, TaskPreview,
    TaskPreviewEnvelope, TaskPreviewRequest, TaskRecord, TaskStatus, Verdict, WorkError,
};
use work_operations::{
    new_task, retire_task, revise_task, validate_candidate, validate_task_graph,
};

use super::{all_tasks, only, read_requirement_acceptance, read_task, task_history};
use crate::port::{RecordStore, StoredRecord};
use crate::usecase::{check_schema, latest, not_found, read_discussion};

fn violation(message: impl Into<String>) -> WorkError {
    WorkError::new(Reason::RuleViolation, message)
}
fn conflict(message: impl Into<String>) -> WorkError {
    WorkError::new(Reason::VersionConflict, message)
}

#[derive(Default)]
struct Review {
    records: BTreeMap<(RecordKind, RecordId), Option<u32>>,
    collections: BTreeMap<CollectionScope, Vec<RecordRef>>,
}

impl Review {
    fn record(
        &mut self,
        kind: RecordKind,
        id: &RecordId,
        version: Option<u32>,
    ) -> Result<(), WorkError> {
        let key = (kind, id.clone());
        if let Some(previous) = self.records.insert(key, version)
            && previous != version
        {
            return Err(conflict("inconsistent observed dependency version"));
        }
        Ok(())
    }

    fn current(
        &mut self,
        store: &impl RecordStore,
        kind: RecordKind,
        id: &RecordId,
    ) -> Result<u32, WorkError> {
        let version = latest(store, kind, id)?;
        store.read(kind, id, version)?;
        self.record(kind, id, Some(version))?;
        Ok(version)
    }

    fn collection(
        &mut self,
        store: &impl RecordStore,
        scope: CollectionScope,
    ) -> Result<Vec<RecordRef>, WorkError> {
        let refs = store.related_refs(&scope)?;
        if let Some(previous) = self.collections.insert(scope, refs.clone())
            && previous != refs
        {
            return Err(conflict("inconsistent observed related collection"));
        }
        for item in &refs {
            self.record(item.kind, &item.id, Some(item.version))?;
        }
        Ok(refs)
    }

    fn finish(mut self, store: &impl RecordStore) -> Result<ReviewedDependencies, WorkError> {
        // Every reviewed subject has a correction collection, including an
        // explicitly empty one. Corrections themselves are immutable evidence.
        let subjects: Vec<_> = self.records.keys().cloned().collect();
        for (kind, id) in subjects {
            if kind != RecordKind::Correction {
                self.collection(
                    store,
                    CollectionScope::CorrectionsForRecord {
                        target_kind: kind,
                        target_id: id,
                    },
                )?;
            }
        }
        Ok(ReviewedDependencies {
            records: self
                .records
                .into_iter()
                .map(|((kind, id), version)| only(kind, &id, version))
                .collect(),
            collections: self
                .collections
                .into_iter()
                .map(|(scope, expected)| CollectionPrecondition { scope, expected })
                .collect(),
        })
    }
}

fn checked_reference(store: &impl RecordStore, reference: &DiscussionRef) -> Result<(), WorkError> {
    let record = read_discussion(store, &reference.id, reference.version)?;
    for id in &reference.requirements {
        if !record
            .current_state
            .requirements
            .iter()
            .any(|item| &item.id == id)
        {
            return Err(violation("unknown referenced requirement"));
        }
    }
    for id in &reference.constraints {
        if !record
            .current_state
            .constraints
            .iter()
            .any(|item| &item.id == id)
        {
            return Err(violation("unknown referenced constraint"));
        }
    }
    for id in &reference.decisions {
        if !record
            .current_state
            .decisions
            .iter()
            .any(|item| &item.id == id)
        {
            return Err(violation("unknown referenced decision"));
        }
    }
    Ok(())
}

fn candidate(store: &impl RecordStore, draft: TaskDraft) -> Result<TaskPlanItem, WorkError> {
    Ok(match draft {
        TaskDraft::Create(request) => {
            check_schema(&request.schema, TASK_CREATE_SCHEMA)?;
            if store
                .latest_version(RecordKind::Task, &request.id)?
                .is_some()
            {
                return Err(WorkError::new(Reason::AlreadyExists, "TASK already exists"));
            }
            TaskPlanItem::Create {
                candidate: new_task(request)?,
            }
        }
        TaskDraft::Revise(request) => {
            check_schema(&request.schema, TASK_REVISE_SCHEMA)?;
            let expected_version = request.expected_version;
            let history = task_history(store, &request.id)?;
            let base = history
                .last()
                .ok_or_else(|| not_found(RecordKind::Task, &request.id))?;
            TaskPlanItem::Revise {
                expected_version,
                candidate: revise_task(base, *request, &history)?,
            }
        }
        TaskDraft::Retire(request) => {
            check_schema(&request.schema, TASK_RETIRE_SCHEMA)?;
            let expected_version = request.expected_version;
            let base = read_task(
                store,
                &request.id,
                latest(store, RecordKind::Task, &request.id)?,
            )?;
            TaskPlanItem::Retire {
                expected_version,
                candidate: retire_task(&base, request)?,
            }
        }
        TaskDraft::Keep(task_ref) => {
            if task_ref.kind != RecordKind::Task {
                return Err(violation("Keep requires a TASK reference"));
            }
            if latest(store, RecordKind::Task, &task_ref.id)? != task_ref.version {
                return Err(conflict("Keep reference is no longer current"));
            }
            read_task(store, &task_ref.id, task_ref.version)?;
            TaskPlanItem::Keep { task_ref }
        }
    })
}

fn graph_with(graph: &[TaskRecord], candidate: &TaskRecord) -> Vec<TaskRecord> {
    let mut next = graph.to_vec();
    next.retain(|task| task.id != candidate.id);
    next.push(candidate.clone());
    next
}

fn projected(graph: &[TaskRecord], items: &[TaskPlanItem]) -> Vec<TaskRecord> {
    let mut result = graph.to_vec();
    for item in items {
        if let Some(task) = item.candidate() {
            result = graph_with(&result, task);
        }
    }
    result
}

/// Search only publication order; Host still decides execution order and
/// parallelism. Each intermediate formal graph must be valid. Memoization
/// avoids revisiting equivalent published subsets.
fn safe_order(graph: &[TaskRecord], pending: &[TaskRecord]) -> Result<Vec<usize>, WorkError> {
    fn search(
        graph: &[TaskRecord],
        pending: &[TaskRecord],
        done: &mut BTreeSet<usize>,
        rejected: &mut BTreeSet<Vec<usize>>,
        order: &mut Vec<usize>,
    ) -> bool {
        if done.len() == pending.len() {
            return true;
        }
        let key = done.iter().copied().collect::<Vec<_>>();
        if rejected.contains(&key) {
            return false;
        }
        for (index, task) in pending.iter().enumerate() {
            if done.contains(&index) {
                continue;
            }
            let next = graph_with(graph, task);
            if validate_task_graph(&next).is_err() {
                continue;
            }
            done.insert(index);
            order.push(index);
            if search(&next, pending, done, rejected, order) {
                return true;
            }
            order.pop();
            done.remove(&index);
        }
        rejected.insert(key);
        false
    }
    let mut order = Vec::new();
    if search(
        graph,
        pending,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
        &mut order,
    ) {
        Ok(order)
    } else {
        Err(violation("no safe sequence of single-record publications"))
    }
}

fn selected_tasks(
    store: &impl RecordStore,
    items: &[TaskPlanItem],
) -> Result<Vec<TaskRecord>, WorkError> {
    items
        .iter()
        .map(|item| match item {
            TaskPlanItem::Keep { task_ref } => read_task(store, &task_ref.id, task_ref.version),
            _ => item
                .candidate()
                .cloned()
                .ok_or_else(|| violation("missing canonical candidate")),
        })
        .collect()
}

fn coverage(
    store: &impl RecordStore,
    plan: &TaskPreview,
    tasks: &[TaskRecord],
    review: &mut Review,
) -> Result<(), WorkError> {
    let mut scope = BTreeMap::new();
    let mut discussions = BTreeSet::new();
    for reference in &plan.discussion_refs {
        if !discussions.insert(reference.id.clone()) {
            return Err(violation("duplicate planning Discussion"));
        }
        let record = read_discussion(store, &reference.id, reference.version)?;
        let current = review.current(store, RecordKind::Discussion, &reference.id)?;
        if current != reference.version {
            return Err(conflict(
                "planning scope must use the reviewed current Discussion",
            ));
        }
        let requirements = &record.current_state.requirements;
        let ids: Vec<_> = match &reference.scope {
            PlanningScope::All => requirements.iter().map(|item| item.id.clone()).collect(),
            PlanningScope::Requirements { requirement_ids } => {
                let distinct: BTreeSet<_> = requirement_ids.iter().collect();
                if distinct.len() != requirement_ids.len()
                    || requirement_ids
                        .iter()
                        .any(|id| !requirements.iter().any(|item| &item.id == id))
                {
                    return Err(violation("invalid selected requirement scope"));
                }
                requirement_ids.clone()
            }
        };
        for id in ids {
            scope.insert((reference.id.clone(), id), reference.version);
        }
    }

    let mut covered = BTreeSet::new();
    for task in tasks {
        for reference in &task.specification.discussion_refs {
            for id in &reference.requirements {
                let key = (reference.id.clone(), id.clone());
                if let Some(version) = scope.get(&key)
                    && super::validity::covers_reference(store, task, reference, *version)?
                {
                    covered.insert(key);
                }
            }
        }
    }
    let mut resolved = BTreeSet::new();
    for resolution in &plan.requirement_resolutions {
        let reference = &resolution.discussion_ref;
        let key = (reference.id.clone(), resolution.requirement_id.clone());
        if reference.kind != RecordKind::Discussion
            || scope.get(&key) != Some(&reference.version)
            || !resolved.insert(key.clone())
        {
            return Err(violation(
                "requirement resolution must name one unique selected requirement",
            ));
        }
        let record = read_discussion(store, &reference.id, reference.version)?;
        match &resolution.resolution {
            Resolution::Deferred { decision_id } => {
                if !record.current_state.decisions.iter().any(|decision| {
                    &decision.id == decision_id
                        && decision
                            .deferred_requirement_ids
                            .contains(&resolution.requirement_id)
                }) {
                    return Err(violation("deferred resolution has no effective decision"));
                }
            }
            Resolution::AlreadySatisfied { acceptance_ref } => {
                if acceptance_ref.kind != RecordKind::RequirementAcceptance {
                    return Err(violation(
                        "already_satisfied requires Requirement Acceptance",
                    ));
                }
                let newest = review.current(store, acceptance_ref.kind, &acceptance_ref.id)?;
                if newest != acceptance_ref.version {
                    return Err(conflict("requirement resolution uses outdated Acceptance"));
                }
                let acceptance = read_requirement_acceptance(store, &acceptance_ref.id, newest)?;
                if acceptance.discussion_id != reference.id {
                    return Err(violation("Acceptance belongs to another Discussion"));
                }
                let history = (1..=reference.version)
                    .map(|version| read_discussion(store, &reference.id, version))
                    .collect::<Result<Vec<_>, _>>()?;
                let related = review.collection(
                    store,
                    CollectionScope::TasksForDiscussion {
                        discussion_id: reference.id.clone(),
                    },
                )?;
                let mut ids: BTreeSet<_> = related.into_iter().map(|item| item.id).collect();
                for conclusion in &acceptance.conclusions {
                    ids.extend(conclusion.task_refs.iter().map(|item| item.id.clone()));
                }
                let histories = ids
                    .iter()
                    .map(|id| task_history(store, id))
                    .collect::<Result<Vec<_>, _>>()?;
                let scope = RequirementScope::Requirement {
                    requirement_id: resolution.requirement_id.clone(),
                };
                let (state, evidence) = super::validity::effective_requirement(
                    store,
                    &acceptance,
                    &histories,
                    &scope,
                    &history,
                )?;
                for item in evidence.records {
                    review.record(item.kind, &item.id, item.latest)?;
                }
                for collection in evidence.collections {
                    if review.collection(store, collection.scope)? != collection.expected {
                        return Err(conflict("evidence correction collection changed"));
                    }
                }
                if state.verdict != Some(Verdict::Passed) || state.needs_reconfirm {
                    return Err(violation(
                        "already_satisfied requires current passing scoped evidence",
                    ));
                }
                if let Some(conclusion) = acceptance
                    .conclusions
                    .iter()
                    .rev()
                    .find(|item| item.scope == scope)
                {
                    // This resolution must remain valid after the entire plan,
                    // not merely before its own candidate publications.
                    let mut projected = histories.clone();
                    for item in &plan.tasks {
                        if let Some(candidate) = item.candidate() {
                            if let Some(history) = projected.iter_mut().find(|history| {
                                history.last().is_some_and(|t| t.id == candidate.id)
                            }) {
                                if history
                                    .last()
                                    .is_some_and(|task| task.version < candidate.version)
                                {
                                    history.push(candidate.clone());
                                }
                            } else {
                                projected.push(vec![candidate.clone()]);
                            }
                            if candidate.status == TaskStatus::Retired
                                && conclusion.task_refs.iter().any(|r| r.id == candidate.id)
                            {
                                return Err(violation(
                                    "plan retires evidence for an already satisfied requirement",
                                ));
                            }
                        }
                    }
                    if work_operations::scoped_requirement_state(
                        Some(&acceptance),
                        &projected,
                        &scope,
                        &history,
                    )
                    .needs_reconfirm
                    {
                        return Err(violation(
                            "plan invalidates an already satisfied requirement",
                        ));
                    }
                    for id in &conclusion.source_ids {
                        review.current(store, RecordKind::Source, id)?;
                    }
                    for item in conclusion
                        .task_refs
                        .iter()
                        .chain(conclusion.correction_refs.iter())
                    {
                        store.read(item.kind, &item.id, item.version)?;
                        review.current(store, item.kind, &item.id)?;
                    }
                }
            }
        }
        covered.insert(key);
    }
    if scope.keys().any(|key| !covered.contains(key)) {
        return Err(violation(
            "selected requirement has no TASK or formal resolution",
        ));
    }
    Ok(())
}

/// Read-only planning uses current observed data, but it is never approval.
/// The Host must return the exact observed dependencies when saving Preview.
pub fn task_plan(
    store: &impl RecordStore,
    request: TaskPlanRequest,
) -> Result<TaskPreview, WorkError> {
    check_schema(&request.schema, TASK_PLAN_SCHEMA)?;
    let mut ids = BTreeSet::new();
    let mut items = Vec::new();
    for draft in request.drafts {
        let item = candidate(store, draft)?;
        if !ids.insert(item.id().clone()) {
            return Err(violation("a plan may address a TASK only once"));
        }
        items.push(item);
    }
    let existing = all_tasks(store)?;
    let after = projected(&existing, &items);
    validate_task_graph(&after)?;
    let pending = items
        .iter()
        .filter_map(|item| item.candidate().cloned())
        .collect::<Vec<_>>();
    safe_order(&existing, &pending)?;

    // Candidate generation and the observation of the graph must agree.
    for item in &items {
        let actual = existing
            .iter()
            .find(|task| &task.id == item.id())
            .map(|task| task.version);
        if actual != item.before() {
            return Err(conflict("TASK changed during planning"));
        }
    }
    let mut plan = TaskPreview {
        id: request.id,
        discussion_refs: request.discussion_refs,
        tasks: items,
        requirement_resolutions: request.requirement_resolutions,
        reviewed_dependencies: ReviewedDependencies {
            records: Vec::new(),
            collections: Vec::new(),
        },
    };
    plan.reviewed_dependencies = review_plan(store, &plan, &existing, &after)?;
    Ok(plan)
}

/// Derive the necessary dependency set again from the actual plan. Include
/// the immutable before-state even after some approved candidates were published.
fn review_plan(
    store: &impl RecordStore,
    plan: &TaskPreview,
    existing: &[TaskRecord],
    after: &[TaskRecord],
) -> Result<ReviewedDependencies, WorkError> {
    let mut review = Review::default();
    let selected = selected_tasks(store, &plan.tasks)?;
    let ids: BTreeSet<_> = plan.tasks.iter().map(|item| item.id().clone()).collect();
    let mut before = Vec::new();
    for item in &plan.tasks {
        if let Some(version) = item.before() {
            before.push(read_task(store, item.id(), version)?);
        }
    }
    let mut discussion_ids: BTreeSet<_> = plan
        .discussion_refs
        .iter()
        .map(|item| item.id.clone())
        .collect();
    for task in selected.iter().chain(before.iter()) {
        for reference in &task.specification.discussion_refs {
            checked_reference(store, reference)?;
            discussion_ids.insert(reference.id.clone());
            let pinned = read_discussion(store, &reference.id, reference.version)?;
            for source in &pinned.source_ids {
                review.current(store, RecordKind::Source, source)?;
            }
        }
        for id in &task.specification.source_ids {
            review.current(store, RecordKind::Source, id)?;
        }
    }
    let mut relevant = ids.clone();
    for id in discussion_ids {
        let version = review.current(store, RecordKind::Discussion, &id)?;
        let discussion = read_discussion(store, &id, version)?;
        for source in &discussion.source_ids {
            review.current(store, RecordKind::Source, source)?;
        }
        let members = review.collection(
            store,
            CollectionScope::TasksForDiscussion {
                discussion_id: id.clone(),
            },
        )?;
        relevant.extend(members.into_iter().map(|item| item.id));
        review.collection(
            store,
            CollectionScope::RequirementAcceptanceForDiscussion { discussion_id: id },
        )?;
    }

    // Protect both directions of the affected hard-dependency component,
    // including empty reverse collections where a new dependent could appear.
    let mut inspected = BTreeSet::new();
    while let Some(id) = relevant.iter().find(|id| !inspected.contains(*id)).cloned() {
        inspected.insert(id.clone());
        let previous = existing.iter().find(|task| task.id == id);
        review.record(RecordKind::Task, &id, previous.map(|task| task.version))?;
        let members = review.collection(
            store,
            CollectionScope::TasksDependingOnTask {
                task_id: id.clone(),
            },
        )?;
        relevant.extend(members.into_iter().map(|item| item.id));
        review.collection(
            store,
            CollectionScope::TaskAcceptanceForTask {
                task_id: id.clone(),
            },
        )?;
        review.collection(
            store,
            CollectionScope::ExecutionsForTask {
                task_id: id.clone(),
            },
        )?;
        for task in existing
            .iter()
            .chain(after.iter())
            .chain(before.iter())
            .filter(|task| task.id == id)
        {
            relevant.extend(task.specification.dependencies.iter().cloned());
        }
    }
    coverage(store, plan, &selected, &mut review)?;
    review.finish(store)
}

pub fn task_preview(
    store: &impl RecordStore,
    request: TaskPreviewRequest,
) -> Result<TaskPreviewEnvelope, WorkError> {
    check_schema(&request.schema, TASK_PREVIEW_SCHEMA)?;
    let plan = task_plan(store, request.plan)?;
    if plan.reviewed_dependencies != request.reviewed_dependencies {
        return Err(conflict(
            "reviewed dependencies differ from the actual plan",
        ));
    }
    store.save_preview(&plan, request.expected_digest.as_deref())
}

pub fn task_preview_show(
    store: &impl RecordStore,
    id: &RecordId,
) -> Result<TaskPreviewEnvelope, WorkError> {
    store
        .read_preview(id)?
        .ok_or_else(|| WorkError::new(Reason::NotFound, "working Preview not found"))
}

/// Advance the expected snapshot only for an exact approved publication.
/// Related collections are adjusted by structured membership, not re-read as
/// new approval evidence.
fn advance(expected: &mut ReviewedDependencies, candidate: &TaskRecord) -> Result<(), WorkError> {
    let record = StoredRecord::Task(candidate.clone());
    let item = expected
        .records
        .iter_mut()
        .find(|item| item.kind == RecordKind::Task && item.id == candidate.id)
        .ok_or_else(|| violation("candidate missing reviewed version"))?;
    item.latest = Some(candidate.version);
    for collection in &mut expected.collections {
        if collection.scope.record_kind() != RecordKind::Task {
            continue;
        }
        collection.expected.retain(|item| item.id != candidate.id);
        if record.belongs_to(&collection.scope) {
            collection.expected.push(record.reference());
            collection.expected.sort_by(|a, b| a.id.cmp(&b.id));
        }
    }
    Ok(())
}

struct ApplyPreflight {
    expected: ReviewedDependencies,
    pending: Vec<TaskRecord>,
    order: Vec<usize>,
    results: Vec<RecordRef>,
}

/// Read-only validation used both during review and immediately before Apply.
/// No lock is held across Host approval or individual record publications.
fn preflight(
    store: &impl RecordStore,
    envelope: &TaskPreviewEnvelope,
) -> Result<ApplyPreflight, WorkError> {
    let plan = &envelope.preview;
    let mut expected = plan.reviewed_dependencies.clone();
    let mut pending = Vec::new();
    let mut results = Vec::new();
    let mut seen = BTreeSet::new();
    for item in &plan.tasks {
        if !seen.insert(item.id().clone()) {
            return Err(violation("duplicate TASK in approved plan"));
        }
        let actual = store.latest_version(RecordKind::Task, item.id())?;
        if let Some(candidate) = item.candidate() {
            let history = (1..=item.before().unwrap_or(0))
                .map(|version| read_task(store, item.id(), version))
                .collect::<Result<Vec<_>, _>>()?;
            validate_candidate(item, &history)?;
            if candidate.version
                != item
                    .before()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(|| violation("version overflow"))?
            {
                return Err(violation("invalid canonical candidate version"));
            }
            if actual == Some(candidate.version)
                && read_task(store, &candidate.id, candidate.version)? == *candidate
            {
                advance(&mut expected, candidate)?;
            } else if actual == item.before() {
                pending.push(candidate.clone());
            } else {
                return Err(conflict(
                    "TASK differs from expected before and approved after",
                ));
            }
            results.push(StoredRecord::Task(candidate.clone()).reference());
        } else if let TaskPlanItem::Keep { task_ref } = item {
            if task_ref.kind != RecordKind::Task || actual != Some(task_ref.version) {
                return Err(conflict("kept TASK changed"));
            }
            results.push(task_ref.clone());
        }
    }

    // No record is published before the complete graph/order and all
    // exact reviewed preconditions have been checked.
    let graph = all_tasks(store)?;
    let after = projected(&graph, &plan.tasks);
    validate_task_graph(&after)?;
    let order = safe_order(&graph, &pending)?;
    store.check_approved(&plan.id, &envelope.digest, &expected)?;
    if review_plan(store, plan, &graph, &after)? != expected {
        return Err(conflict(
            "approved Preview has incomplete or inconsistent dependencies",
        ));
    }
    Ok(ApplyPreflight {
        expected,
        pending,
        order,
        results,
    })
}

pub(super) fn check_plan(
    store: &impl RecordStore,
    envelope: &TaskPreviewEnvelope,
) -> Result<(), WorkError> {
    preflight(store, envelope).map(|_| ())
}

pub fn task_apply(
    store: &impl RecordStore,
    request: TaskApplyRequest,
) -> Result<Vec<RecordRef>, WorkError> {
    check_schema(&request.schema, TASK_APPLY_SCHEMA)?;
    let envelope = task_preview_show(store, &request.id)?;
    if envelope.digest != request.approved_digest {
        return Err(WorkError::new(
            Reason::ApprovalMismatch,
            "approved Preview digest differs",
        ));
    }
    let ApplyPreflight {
        mut expected,
        pending,
        order,
        results,
    } = preflight(store, &envelope)?;
    for index in order {
        let candidate = &pending[index];
        let record = StoredRecord::Task(candidate.clone());
        store.write_approved(&request.id, &request.approved_digest, &expected, &record)?;
        advance(&mut expected, candidate)?;
    }
    // Failure or uncertainty retains the original Preview; exact completed
    // candidates are recognized on retry from the immutable formal records.
    store.remove_approved(&request.id, &request.approved_digest, &expected)?;
    Ok(results)
}
