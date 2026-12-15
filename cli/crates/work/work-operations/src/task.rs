//! Rules for TASK, Execution/Attempt and the two Acceptance layers.
//!
//! Acceptance conclusions are reported by the AI/Host or a named user; these
//! rules only check shape, references and the completion condition, never
//! whether a conclusion is true.

use std::collections::{BTreeMap, BTreeSet};

mod candidate;
pub use candidate::validate_candidate;

use work_model::{
    AcceptanceStatus, Attempt, ConclusionInput, CriterionState, EXECUTION_SCHEMA, ExecutionRecord,
    ExecutionRecordRequest, Item, REQUIREMENT_ACCEPTANCE_SCHEMA, Reason, RecordId, RecordKind,
    ReferenceChanges, RequiredText, RequirementAcceptanceRecord,
    RequirementAcceptanceRecordRequest, RequirementConclusion, RequirementScope, RequirementState,
    Retirement, Revision, TASK_ACCEPTANCE_SCHEMA, TASK_SCHEMA, TaskAcceptanceRecord,
    TaskAcceptanceRecordRequest, TaskConclusion, TaskCreateRequest, TaskRecord, TaskRetireRequest,
    TaskReviseRequest, TaskSpecification, TaskStatus, Verdict, WorkError,
};

fn violation(message: impl Into<String>) -> WorkError {
    WorkError::new(Reason::RuleViolation, message)
}

fn require(field: &'static str, value: &str) -> Result<(), WorkError> {
    RequiredText::parse(field, value)
        .map(|_| ())
        .map_err(WorkError::from)
}

fn require_all(field: &'static str, values: &[String]) -> Result<(), WorkError> {
    values.iter().try_for_each(|value| require(field, value))
}

fn require_unique_ids(field: &str, ids: &[RecordId]) -> Result<(), WorkError> {
    let mut seen = BTreeSet::new();
    if ids.iter().all(|id| seen.insert(id)) {
        Ok(())
    } else {
        Err(violation(format!("duplicate {field} link")))
    }
}

pub(crate) fn check_items(items: &[Item]) -> Result<(), WorkError> {
    let mut seen = BTreeSet::new();
    for item in items {
        require("item.id", &item.id)?;
        require("item.text", &item.text)?;
        if !seen.insert(&item.id) {
            return Err(violation("duplicate item ID"));
        }
    }
    Ok(())
}

pub(crate) fn check_specification(
    spec: &TaskSpecification,
    id: &RecordId,
) -> Result<(), WorkError> {
    require("title", &spec.title)?;
    require("goal", &spec.goal)?;
    if spec.deliverables.is_empty() || spec.criteria.is_empty() {
        return Err(violation(
            "a TASK needs at least one deliverable and criterion",
        ));
    }
    check_items(&spec.deliverables)?;
    check_items(&spec.constraints)?;
    check_items(&spec.decisions)?;
    require_unique_ids("dependency", &spec.dependencies)?;
    if spec.dependencies.contains(id) {
        return Err(violation("a TASK cannot depend on itself"));
    }
    if spec.discussion_refs.is_empty() {
        return Err(violation("a TASK needs at least one Discussion reference"));
    }
    let mut discussions = BTreeSet::new();
    for reference in &spec.discussion_refs {
        if reference.version == 0 || !discussions.insert(&reference.id) {
            return Err(violation("duplicate or invalid Discussion reference"));
        }
        for items in [
            &reference.requirements,
            &reference.constraints,
            &reference.decisions,
        ] {
            require_all("discussion item ID", items)?;
            if items.iter().collect::<BTreeSet<_>>().len() != items.len() {
                return Err(violation("duplicate Discussion item reference"));
            }
        }
    }
    let mut criterion_ids = BTreeSet::new();
    let mut covered = BTreeSet::new();
    for criterion in &spec.criteria {
        require("criterion.id", &criterion.id)?;
        require("criterion.text", &criterion.text)?;
        if !criterion_ids.insert(&criterion.id) {
            return Err(violation("duplicate criterion ID"));
        }
        let mut own = BTreeSet::new();
        for deliverable in &criterion.deliverable_ids {
            if !own.insert(deliverable)
                || !spec.deliverables.iter().any(|item| &item.id == deliverable)
            {
                return Err(violation(
                    "criterion has an invalid or duplicate deliverable reference",
                ));
            }
            covered.insert(deliverable.as_str());
        }
    }
    if spec
        .deliverables
        .iter()
        .any(|item| !covered.contains(item.id.as_str()))
    {
        return Err(violation(
            "every deliverable needs a referenced acceptance criterion",
        ));
    }
    Ok(())
}

pub fn new_task(request: TaskCreateRequest) -> Result<TaskRecord, WorkError> {
    check_specification(&request.specification, &request.id)?;
    Ok(TaskRecord {
        schema: TASK_SCHEMA.to_owned(),
        id: request.id,
        version: 1,
        specification: request.specification,
        status: TaskStatus::Open,
        revision: None,
        retirement: None,
    })
}

fn version_conflict(expected: u32, actual: u32) -> WorkError {
    WorkError::new(
        Reason::VersionConflict,
        format!("expected version {expected} but latest is {actual}"),
    )
}

fn patch_refs(active: &mut Vec<RecordId>, changes: ReferenceChanges) -> Result<(), WorkError> {
    let mut touched = BTreeSet::new();
    for id in changes.add {
        if active.contains(&id) || !touched.insert(id.clone()) {
            return Err(violation("duplicate reference change"));
        }
        active.push(id);
    }
    for id in changes.remove {
        if !touched.insert(id.clone()) {
            return Err(violation("duplicate reference change"));
        }
        let position = active
            .iter()
            .position(|item| item == &id)
            .ok_or_else(|| violation("unknown reference"))?;
        active.remove(position);
    }
    Ok(())
}

pub fn revise_task(
    base: &TaskRecord,
    request: TaskReviseRequest,
    history: &[TaskRecord],
) -> Result<TaskRecord, WorkError> {
    use crate::discussion::change_items;
    if request.expected_version != base.version {
        return Err(version_conflict(request.expected_version, base.version));
    }
    if request.id != base.id || base.status == TaskStatus::Retired {
        return Err(violation("cannot revise this TASK"));
    }
    require("reason", &request.reason)?;
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    let spec = &mut next.specification;
    let changes = request.changes;
    if let Some(value) = changes.title {
        spec.title = value;
    }
    if let Some(value) = changes.goal {
        spec.goal = value;
    }
    change_items(
        &mut spec.discussion_refs,
        changes.discussion_refs,
        |item| item.id.as_str(),
        |item| item.id.as_str(),
        BTreeSet::new(),
    )?;
    change_items(
        &mut spec.deliverables,
        changes.deliverables,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|task| task.specification.deliverables.iter())
            .map(|item| item.id.clone())
            .collect(),
    )?;
    change_items(
        &mut spec.constraints,
        changes.constraints,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|task| task.specification.constraints.iter())
            .map(|item| item.id.clone())
            .collect(),
    )?;
    change_items(
        &mut spec.decisions,
        changes.decisions,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|task| task.specification.decisions.iter())
            .map(|item| item.id.clone())
            .collect(),
    )?;
    change_items(
        &mut spec.criteria,
        changes.criteria,
        |item| &item.id,
        |item| &item.text,
        history
            .iter()
            .flat_map(|task| task.specification.criteria.iter())
            .map(|item| item.id.clone())
            .collect(),
    )?;
    patch_refs(&mut spec.dependencies, changes.dependencies)?;
    check_specification(spec, &next.id)?;

    let previous = &base.specification;
    let changed_deliverables: BTreeSet<_> = previous
        .deliverables
        .iter()
        .filter(|item| !spec.deliverables.contains(item))
        .chain(
            spec.deliverables
                .iter()
                .filter(|item| !previous.deliverables.contains(item)),
        )
        .map(|item| item.id.as_str())
        .collect();
    let mut affected: BTreeSet<String> = spec
        .criteria
        .iter()
        .filter(|criterion| {
            !previous.criteria.contains(criterion)
                || criterion
                    .deliverable_ids
                    .iter()
                    .any(|id| changed_deliverables.contains(id.as_str()))
        })
        .map(|criterion| criterion.id.clone())
        .collect();
    for id in request.reconfirm_criteria {
        if !spec.criteria.iter().any(|criterion| criterion.id == id) {
            return Err(violation(format!("unknown criterion to reconfirm: {id}")));
        }
        affected.insert(id);
    }
    let mut impacts = BTreeSet::new();
    for impact in request.reconfirm_requirements {
        check_requirement_scope(&impact.scope)?;
        let references = previous
            .discussion_refs
            .iter()
            .chain(spec.discussion_refs.iter());
        if !references
            .filter(|r| r.id == impact.discussion_id)
            .any(|r| match &impact.scope {
                RequirementScope::Discussion => true,
                RequirementScope::Requirement { requirement_id } => {
                    r.requirements.contains(requirement_id)
                }
            })
        {
            return Err(violation(
                "requirement impact must name an associated scope",
            ));
        }
        impacts.insert(impact);
    }
    if *spec == *previous && affected.is_empty() && impacts.is_empty() {
        return Err(WorkError::new(
            Reason::InvalidRequest,
            "the revision changes nothing",
        ));
    }
    next.status = TaskStatus::Open;
    next.revision = Some(Revision {
        reason: request.reason,
        affected_criteria: affected.into_iter().collect(),
        reconfirm_requirements: impacts.into_iter().collect(),
    });
    Ok(next)
}

pub fn retire_task(base: &TaskRecord, request: TaskRetireRequest) -> Result<TaskRecord, WorkError> {
    if request.expected_version != base.version {
        return Err(version_conflict(request.expected_version, base.version));
    }
    if request.id != base.id || base.status == TaskStatus::Retired {
        return Err(violation("cannot retire this TASK"));
    }
    require("reason", &request.reason)?;
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    next.status = TaskStatus::Retired;
    next.revision = None;
    next.retirement = Some(Retirement {
        reason: request.reason,
    });
    Ok(next)
}

/// Validate the effective graph. Retired specifications are historical only.
pub fn validate_task_graph(tasks: &[TaskRecord]) -> Result<(), WorkError> {
    let mut graph = BTreeMap::new();
    for task in tasks {
        if graph.insert(task.id.clone(), task).is_some() {
            return Err(
                violation("duplicate TASK in graph").with_record(RecordKind::Task, &task.id)
            );
        }
        check_specification(&task.specification, &task.id)
            .map_err(|error| error.with_record(RecordKind::Task, &task.id))?;
    }
    fn visit(
        id: &RecordId,
        graph: &BTreeMap<RecordId, &TaskRecord>,
        visiting: &mut BTreeSet<RecordId>,
        visited: &mut BTreeSet<RecordId>,
    ) -> Result<(), WorkError> {
        if visited.contains(id) {
            return Ok(());
        }
        if !visiting.insert(id.clone()) {
            return Err(violation("cyclic TASK dependency").with_record(RecordKind::Task, id));
        }
        let task = graph
            .get(id)
            .ok_or_else(|| violation("unknown TASK dependency"))?;
        if task.status != TaskStatus::Retired {
            for dependency in &task.specification.dependencies {
                let upstream = graph.get(dependency).ok_or_else(|| {
                    violation("unknown TASK dependency")
                        .with_record(RecordKind::Task, id)
                        .with_record(RecordKind::Task, dependency)
                })?;
                if upstream.status == TaskStatus::Retired && task.status == TaskStatus::Open {
                    return Err(violation("open TASK depends on a retired TASK")
                        .with_record(RecordKind::Task, id)
                        .with_record(RecordKind::Task, dependency));
                }
                if upstream.status != TaskStatus::Retired {
                    visit(dependency, graph, visiting, visited)?;
                }
            }
        }
        visiting.remove(id);
        visited.insert(id.clone());
        Ok(())
    }
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    for id in graph.keys() {
        visit(id, &graph, &mut visiting, &mut visited)?;
    }
    Ok(())
}

/// State of every criterion of the newest TASK version.
///
/// A conclusion counts only when it was judged on a version at or after the
/// last version that introduced, changed or reconfirmed its criterion.
pub fn criterion_states(
    history: &[TaskRecord],
    acceptance: Option<&TaskAcceptanceRecord>,
) -> Vec<CriterionState> {
    let Some(latest) = history.last() else {
        return Vec::new();
    };
    let mut since: BTreeMap<&str, u32> = BTreeMap::new();
    for (index, task) in history.iter().enumerate() {
        let previous = index.checked_sub(1).map(|before| &history[before]);
        for criterion in &task.specification.criteria {
            let unchanged = previous
                .and_then(|before| {
                    before
                        .specification
                        .criteria
                        .iter()
                        .find(|item| item.id == criterion.id)
                })
                .is_some_and(|item| item == criterion);
            let reconfirmed = task
                .revision
                .as_ref()
                .is_some_and(|revision| revision.affected_criteria.contains(&criterion.id));
            if !unchanged || reconfirmed {
                since.insert(&criterion.id, task.version);
            }
        }
    }
    latest
        .specification
        .criteria
        .iter()
        .map(|criterion| {
            let own: Vec<&TaskConclusion> = acceptance
                .map(|record| {
                    record
                        .conclusions
                        .iter()
                        .filter(|item| item.criterion_id == criterion.id)
                        .collect()
                })
                .unwrap_or_default();
            let floor = since.get(criterion.id.as_str()).copied().unwrap_or(1);
            let status = match own.iter().rev().find(|item| item.task_version >= floor) {
                Some(item) if item.verdict == Verdict::Passed => AcceptanceStatus::Passed,
                Some(_) => AcceptanceStatus::Failed,
                None if own.is_empty() => AcceptanceStatus::Missing,
                None => AcceptanceStatus::NeedsReconfirm,
            };
            CriterionState {
                criterion_id: criterion.id.clone(),
                status,
            }
        })
        .collect()
}

/// A TASK may complete only when it is open and every formal criterion has a
/// current passing conclusion.
pub fn completion_blockers(states: &[CriterionState]) -> Vec<String> {
    states
        .iter()
        .filter(|state| state.status != AcceptanceStatus::Passed)
        .map(|state| format!("{} is {:?}", state.criterion_id, state.status))
        .collect()
}

pub fn complete_task(
    base: &TaskRecord,
    expected_version: u32,
    states: &[CriterionState],
) -> Result<TaskRecord, WorkError> {
    if expected_version != base.version {
        return Err(version_conflict(expected_version, base.version));
    }
    if base.status != TaskStatus::Open {
        return Err(violation("only an open TASK may complete"));
    }
    if states.len() != base.specification.criteria.len()
        || base.specification.criteria.iter().any(|criterion| {
            !states
                .iter()
                .any(|state| state.criterion_id == criterion.id)
        })
    {
        return Err(violation("missing current criterion state"));
    }
    let blockers = completion_blockers(states);
    if !blockers.is_empty() {
        return Err(violation(format!(
            "required acceptance is not passed: {}",
            blockers.join(", ")
        )));
    }
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    next.status = TaskStatus::Completed;
    next.revision = None;
    Ok(next)
}

fn attempt_of(request: ExecutionRecordRequest, task_version: u32) -> Result<Attempt, WorkError> {
    if request.task_version == 0 || request.task_version != task_version {
        return Err(violation("invalid actual TASK version"));
    }
    let input = request.attempt;
    let attempt = Attempt {
        id: input.id,
        task_version,
        result: input.result,
        changes: input.changes,
        anomalies: input.anomalies,
        verification: input.verification,
        evidence: input.evidence,
    };
    check_attempt(&attempt)?;
    Ok(attempt)
}

pub(crate) fn check_attempt(attempt: &Attempt) -> Result<(), WorkError> {
    if attempt.task_version == 0 {
        return Err(violation("invalid actual TASK version"));
    }
    require("attempt.id", &attempt.id)?;
    require_all("change", &attempt.changes)?;
    require_all("anomaly", &attempt.anomalies)?;
    require_all("verification", &attempt.verification)?;
    require_all("evidence", &attempt.evidence)
}

/// First version of an Execution, holding its first attempt.
pub fn new_execution(
    request: ExecutionRecordRequest,
    task_version: u32,
) -> Result<ExecutionRecord, WorkError> {
    let (id, task_id) = (request.id.clone(), request.task_id.clone());
    Ok(ExecutionRecord {
        schema: EXECUTION_SCHEMA.to_owned(),
        id,
        version: 1,
        task_id,
        attempts: vec![attempt_of(request, task_version)?],
    })
}

/// Next Execution version with one more attempt; earlier attempts stay as is.
pub fn add_attempt(
    base: &ExecutionRecord,
    request: ExecutionRecordRequest,
    expected_version: u32,
    task_version: u32,
) -> Result<ExecutionRecord, WorkError> {
    if expected_version != base.version {
        return Err(version_conflict(expected_version, base.version));
    }
    if request.task_id != base.task_id {
        return Err(violation("an Execution belongs to one TASK"));
    }
    let attempt = attempt_of(request, task_version)?;
    if base.attempts.iter().any(|item| item.id == attempt.id) {
        return Err(violation(format!("duplicate attempt: {}", attempt.id)));
    }
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    next.attempts.push(attempt);
    Ok(next)
}

fn conclusions_of(
    task: &TaskRecord,
    task_version: u32,
    inputs: Vec<ConclusionInput>,
) -> Result<Vec<TaskConclusion>, WorkError> {
    if inputs.is_empty() {
        return Err(violation("at least one conclusion is required"));
    }
    let mut conclusions = Vec::new();
    for input in inputs {
        if !task
            .specification
            .criteria
            .iter()
            .any(|criterion| criterion.id == input.criterion_id)
        {
            return Err(violation(format!(
                "unknown criterion: {}",
                input.criterion_id
            )));
        }
        conclusions.push(TaskConclusion {
            criterion_id: input.criterion_id,
            task_version,
            verdict: input.verdict,
            evidence: input.evidence,
            origin: input.origin,
            correction_refs: input.correction_refs,
            dependency_refs: input.dependency_refs,
        });
    }
    check_task_conclusion_batch(&task.id, &conclusions)?;
    Ok(conclusions)
}

pub(crate) fn check_task_conclusion(
    task_id: &RecordId,
    conclusion: &TaskConclusion,
) -> Result<(), WorkError> {
    require("criterion_id", &conclusion.criterion_id)?;
    require("evidence", &conclusion.evidence)?;
    if conclusion.task_version == 0 {
        return Err(violation("invalid TASK version"));
    }
    check_record_refs(
        &conclusion.correction_refs,
        work_model::RecordKind::Correction,
        false,
        "invalid or duplicate Correction evidence",
    )?;
    check_record_refs(
        &conclusion.dependency_refs,
        work_model::RecordKind::Task,
        false,
        "invalid or duplicate prerequisite evidence",
    )?;
    if conclusion
        .dependency_refs
        .iter()
        .any(|reference| &reference.id == task_id)
    {
        return Err(violation(
            "a TASK cannot reference itself as prerequisite evidence",
        ));
    }
    Ok(())
}

pub(crate) fn check_task_conclusion_batch(
    task_id: &RecordId,
    conclusions: &[TaskConclusion],
) -> Result<(), WorkError> {
    let first = conclusions
        .first()
        .ok_or_else(|| violation("at least one conclusion is required"))?;
    let mut seen = BTreeSet::new();
    for conclusion in conclusions {
        check_task_conclusion(task_id, conclusion)?;
        if conclusion.task_version != first.task_version {
            return Err(violation("a conclusion batch must use one TASK version"));
        }
        if !seen.insert(&conclusion.criterion_id) {
            return Err(violation("criterion concluded twice in one batch"));
        }
    }
    Ok(())
}

/// Later batches are judged on the latest TASK; equal versions and repeated
/// criteria across batches are legal. Actual batch boundaries need history.
pub(crate) fn check_task_conclusion_order(conclusions: &[TaskConclusion]) -> Result<(), WorkError> {
    if conclusions
        .windows(2)
        .any(|pair| pair[0].task_version > pair[1].task_version)
    {
        return Err(violation(
            "TASK Acceptance conclusion versions cannot decrease",
        ));
    }
    Ok(())
}

/// Shared reference shape; actual existence and approved versions remain Store checks.
pub fn check_record_refs(
    references: &[work_model::RecordRef],
    kind: work_model::RecordKind,
    unique_version: bool,
    message: &'static str,
) -> Result<(), WorkError> {
    let mut seen = BTreeSet::new();
    for reference in references {
        if reference.kind != kind {
            return Err(violation(message));
        }
        if reference.version == 0 {
            return Err(violation("record reference version starts at 1"));
        }
        if kind == work_model::RecordKind::Correction && reference.version != 1 {
            return Err(violation("Correction references must use version 1"));
        }
        if !seen.insert((
            &reference.id,
            if unique_version { reference.version } else { 0 },
        )) {
            return Err(violation(message));
        }
    }
    Ok(())
}

pub(crate) fn check_requirement_scope(scope: &RequirementScope) -> Result<(), WorkError> {
    if let RequirementScope::Requirement { requirement_id } = scope {
        require("requirement_id", requirement_id)?;
    }
    Ok(())
}

pub(crate) fn check_requirement_conclusion(
    conclusion: &RequirementConclusion,
) -> Result<(), WorkError> {
    require("evidence", &conclusion.evidence)?;
    check_requirement_scope(&conclusion.scope)?;
    if conclusion.discussion_version == 0 {
        return Err(violation("invalid Discussion version"));
    }
    check_record_refs(
        &conclusion.task_refs,
        work_model::RecordKind::Task,
        true,
        "invalid or duplicate TASK reference",
    )?;
    check_record_refs(
        &conclusion.correction_refs,
        work_model::RecordKind::Correction,
        false,
        "invalid or duplicate Correction evidence",
    )
}

fn judged_on_latest(task: &TaskRecord, task_version: u32) -> Result<(), WorkError> {
    if task_version == task.version {
        Ok(())
    } else {
        Err(WorkError::new(
            Reason::VersionConflict,
            format!(
                "conclusions were judged on TASK version {task_version} but latest is {}",
                task.version
            ),
        ))
    }
}

pub fn new_task_acceptance(
    request: TaskAcceptanceRecordRequest,
    task: &TaskRecord,
) -> Result<TaskAcceptanceRecord, WorkError> {
    judged_on_latest(task, request.task_version)?;
    Ok(TaskAcceptanceRecord {
        schema: TASK_ACCEPTANCE_SCHEMA.to_owned(),
        id: request.id,
        version: 1,
        task_id: request.task_id,
        conclusions: conclusions_of(task, request.task_version, request.conclusions)?,
    })
}

pub fn append_task_acceptance(
    base: &TaskAcceptanceRecord,
    request: TaskAcceptanceRecordRequest,
    expected_version: u32,
    task: &TaskRecord,
) -> Result<TaskAcceptanceRecord, WorkError> {
    if expected_version != base.version {
        return Err(version_conflict(expected_version, base.version));
    }
    if request.task_id != base.task_id {
        return Err(violation("an acceptance belongs to one TASK"));
    }
    judged_on_latest(task, request.task_version)?;
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    next.conclusions.extend(conclusions_of(
        task,
        request.task_version,
        request.conclusions,
    )?);
    check_task_conclusion_order(&next.conclusions)?;
    Ok(next)
}

fn requirement_conclusion(
    request: RequirementAcceptanceRecordRequest,
    discussion_version: u32,
) -> Result<RequirementConclusion, WorkError> {
    if discussion_version == 0 || discussion_version != request.discussion_version {
        return Err(violation("invalid actual Discussion version"));
    }
    let conclusion = RequirementConclusion {
        discussion_version,
        scope: request.scope,
        verdict: request.verdict,
        evidence: request.evidence,
        origin: request.origin,
        task_refs: request.task_refs,
        correction_refs: request.correction_refs,
    };
    check_requirement_conclusion(&conclusion)?;
    Ok(conclusion)
}

pub fn new_requirement_acceptance(
    request: RequirementAcceptanceRecordRequest,
    discussion_version: u32,
) -> Result<RequirementAcceptanceRecord, WorkError> {
    let (id, discussion_id) = (request.id.clone(), request.discussion_id.clone());
    Ok(RequirementAcceptanceRecord {
        schema: REQUIREMENT_ACCEPTANCE_SCHEMA.to_owned(),
        id,
        version: 1,
        discussion_id,
        conclusions: vec![requirement_conclusion(request, discussion_version)?],
    })
}

pub fn append_requirement_acceptance(
    base: &RequirementAcceptanceRecord,
    request: RequirementAcceptanceRecordRequest,
    expected_version: u32,
    discussion_version: u32,
) -> Result<RequirementAcceptanceRecord, WorkError> {
    if expected_version != base.version {
        return Err(version_conflict(expected_version, base.version));
    }
    if request.discussion_id != base.discussion_id {
        return Err(violation("an acceptance belongs to one Discussion"));
    }
    let mut next = base.clone();
    next.version = base
        .version
        .checked_add(1)
        .ok_or_else(|| violation("version overflow"))?;
    next.conclusions
        .push(requirement_conclusion(request, discussion_version)?);
    Ok(next)
}

/// Requirement state from its own conclusions only. TASK completion never
/// passes it; a TASK revision may ask for it to be confirmed again.
pub fn requirement_state(
    record: Option<&RequirementAcceptanceRecord>,
    linked_tasks: &[Vec<TaskRecord>],
) -> RequirementState {
    scoped_requirement_state(record, linked_tasks, &RequirementScope::Discussion, &[])
}

/// Conclusions are independent by scope. Pure historical rounds do not
/// invalidate them; a direct effective-state change does.
pub fn scoped_requirement_state(
    record: Option<&RequirementAcceptanceRecord>,
    linked_tasks: &[Vec<TaskRecord>],
    scope: &RequirementScope,
    discussion_history: &[work_model::DiscussionRecord],
) -> RequirementState {
    let Some(record) = record else {
        return RequirementState {
            verdict: None,
            needs_reconfirm: false,
        };
    };
    let Some(newest) = record.conclusions.iter().rev().find(|c| &c.scope == scope) else {
        return RequirementState {
            verdict: None,
            needs_reconfirm: false,
        };
    };
    let affected = linked_tasks.iter().any(|history| {
        history.iter().any(|task| {
            task.revision.as_ref().is_some_and(|revision| {
                revision.reconfirm_requirements.iter().any(|impact| {
                    impact.discussion_id == record.discussion_id
                        && (impact.scope == RequirementScope::Discussion
                            || *scope == RequirementScope::Discussion
                            || &impact.scope == scope)
                })
            }) && !newest
                .task_refs
                .iter()
                .any(|item| item.id == task.id && item.version >= task.version)
        })
    });
    let changed = discussion_history.windows(2).any(|pair| {
        if pair[1].version <= newest.discussion_version {
            return false;
        }
        let before = &pair[0].current_state;
        let after = &pair[1].current_state;
        match scope {
            RequirementScope::Discussion => before != after,
            RequirementScope::Requirement { requirement_id } => {
                let old = before
                    .requirements
                    .iter()
                    .find(|item| &item.id == requirement_id);
                let new = after
                    .requirements
                    .iter()
                    .find(|item| &item.id == requirement_id);
                old != new
            }
        }
    });
    RequirementState {
        verdict: Some(newest.verdict),
        needs_reconfirm: affected || changed,
    }
}

#[cfg(test)]
mod tests;
