//! Domain collection contracts. Only formal identity fields are selectable.

use crate::*;
use contract_core::selection::{CollectionContract, CollectionRule, CollectionSelection};
use std::collections::BTreeMap;

type Selections = BTreeMap<String, CollectionSelection>;

macro_rules! rules {
    ($($path:literal => $identity:literal, $ordered:literal);* $(;)?) => {
        &[$(CollectionRule { path:$path,identity:$identity,ordered:$ordered }),*]
    };
}

fn choose<T>(
    selections: &Selections,
    path: &str,
    items: &mut Vec<T>,
    identity: impl Fn(&T) -> Option<&str>,
) {
    if let Some(selection) = selections.get(path) {
        selection.retain(items, identity);
    }
}

fn target_value<'a>(target: &'a StateTarget, identity: &str) -> Option<&'a str> {
    if identity.ends_with(".kind") {
        return Some(match target {
            StateTarget::Goal => "goal",
            StateTarget::Requirement { .. } => "requirement",
            StateTarget::Constraint { .. } => "constraint",
            StateTarget::Decision { .. } => "decision",
        });
    }
    match target {
        StateTarget::Goal => None,
        StateTarget::Requirement { id }
        | StateTarget::Constraint { id }
        | StateTarget::Decision { id } => Some(id),
    }
}

fn choose_targets(selections: &Selections, path: &str, targets: &mut Vec<StateTarget>) {
    if let Some(selection) = selections.get(path) {
        let identity = selection.identity().unwrap_or_default();
        selection.retain(targets, |target| target_value(target, identity));
    }
}

impl CollectionContract for RecordWithDerived<DiscussionRecord, DiscussionDerived> {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules![
            "requests"=>"id",true;
            "current_state.requirements"=>"id",false;
            "current_state.constraints"=>"id",false;
            "current_state.decisions"=>"id",false;
            "questions"=>"id",true;
            "questions.options"=>"id",false;
            "pending"=>"id",true;
            "round_evidence"=>"target.id",false;
            "round_evidence"=>"target.kind",false;
            "round_evidence.confirmed_by"=>"id",false;
            "derived.requirements"=>"requirement_id",false;
            "derived.coverage"=>"requirement_id",false;
        ]
    }
    fn apply_selections(&mut self, selections: &Selections) {
        let record = &mut self.record;
        choose(selections, "requests", &mut record.requests, |item| {
            Some(&item.id)
        });
        choose(
            selections,
            "current_state.requirements",
            &mut record.current_state.requirements,
            |item| Some(&item.id),
        );
        choose(
            selections,
            "current_state.constraints",
            &mut record.current_state.constraints,
            |item| Some(&item.id),
        );
        choose(
            selections,
            "current_state.decisions",
            &mut record.current_state.decisions,
            |item| Some(&item.id),
        );
        choose(selections, "questions", &mut record.questions, |item| {
            Some(&item.id)
        });
        for question in &mut record.questions {
            choose(
                selections,
                "questions.options",
                &mut question.options,
                |item| Some(&item.id),
            );
        }
        choose(selections, "pending", &mut record.pending, |item| {
            Some(&item.id)
        });
        if let Some(selection) = selections.get("round_evidence") {
            let identity = selection.identity().unwrap_or_default();
            selection.retain(&mut record.round_evidence, |item| {
                target_value(&item.target, identity)
            });
        }
        for item in &mut record.round_evidence {
            choose(
                selections,
                "round_evidence.confirmed_by",
                &mut item.confirmed_by,
                |item| {
                    Some(match item {
                        EvidenceRef::Request { id } | EvidenceRef::Answer { id } => id,
                    })
                },
            );
        }
        if let Some(derived) = &mut self.derived {
            if let Some(items) = &mut derived.requirements {
                choose(selections, "derived.requirements", items, |item| {
                    Some(&item.requirement_id)
                });
            }
            if let Some(items) = &mut derived.coverage {
                choose(selections, "derived.coverage", items, |item| {
                    Some(&item.requirement_id)
                });
            }
        }
    }
}

impl CollectionContract for RecordWithDerived<TaskRecord, TaskDerived> {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules![
            "specification.discussion_refs"=>"id",false;
            "specification.deliverables"=>"id",false;
            "specification.constraints"=>"id",false;
            "specification.decisions"=>"id",false;
            "specification.criteria"=>"id",false;
            "derived.criteria"=>"criterion_id",false;
            "derived.execution_blockers"=>"id",false;
            "derived.execution_blockers.targets"=>"id",false;
            "derived.execution_blockers.targets"=>"kind",false;
            "derived.other_changes"=>"discussion_id",false;
            "derived.other_changes.targets"=>"id",false;
            "derived.other_changes.targets"=>"kind",false;
        ]
    }
    fn apply_selections(&mut self, selections: &Selections) {
        let spec = &mut self.record.specification;
        choose(
            selections,
            "specification.discussion_refs",
            &mut spec.discussion_refs,
            |item| Some(item.id.as_str()),
        );
        choose(
            selections,
            "specification.deliverables",
            &mut spec.deliverables,
            |item| Some(&item.id),
        );
        choose(
            selections,
            "specification.constraints",
            &mut spec.constraints,
            |item| Some(&item.id),
        );
        choose(
            selections,
            "specification.decisions",
            &mut spec.decisions,
            |item| Some(&item.id),
        );
        choose(
            selections,
            "specification.criteria",
            &mut spec.criteria,
            |item| Some(&item.id),
        );
        if let Some(derived) = &mut self.derived {
            if let Some(items) = &mut derived.criteria {
                choose(selections, "derived.criteria", items, |item| {
                    Some(&item.criterion_id)
                });
            }
            if let Some(items) = &mut derived.execution_blockers {
                choose(selections, "derived.execution_blockers", items, |item| {
                    Some(item.id.as_str())
                });
                for item in items {
                    if let Some(targets) = &mut item.targets {
                        choose_targets(selections, "derived.execution_blockers.targets", targets);
                    }
                }
            }
            if let Some(items) = &mut derived.other_changes {
                choose(selections, "derived.other_changes", items, |item| {
                    Some(item.discussion_id.as_str())
                });
                for item in items {
                    choose_targets(
                        selections,
                        "derived.other_changes.targets",
                        &mut item.targets,
                    );
                }
            }
        }
    }
}

impl CollectionContract for ExecutionRecord {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules!["attempts"=>"id",true;]
    }
    fn apply_selections(&mut self, selections: &Selections) {
        choose(selections, "attempts", &mut self.attempts, |item| {
            Some(&item.id)
        });
    }
}

impl CollectionContract for TaskAcceptanceRecord {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules!["conclusions"=>"criterion_id",true;"conclusions.correction_refs"=>"id",false;"conclusions.dependency_refs"=>"id",false;]
    }
    fn apply_selections(&mut self, selections: &Selections) {
        choose(selections, "conclusions", &mut self.conclusions, |item| {
            Some(&item.criterion_id)
        });
        for item in &mut self.conclusions {
            choose(
                selections,
                "conclusions.correction_refs",
                &mut item.correction_refs,
                |item| Some(item.id.as_str()),
            );
            choose(
                selections,
                "conclusions.dependency_refs",
                &mut item.dependency_refs,
                |item| Some(item.id.as_str()),
            );
        }
    }
}

impl CollectionContract for RequirementAcceptanceRecord {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules!["conclusions"=>"scope.kind",true;"conclusions"=>"scope.requirement_id",true;"conclusions.task_refs"=>"id",false;"conclusions.correction_refs"=>"id",false;]
    }
    fn apply_selections(&mut self, selections: &Selections) {
        if let Some(selection) = selections.get("conclusions") {
            let kind = selection.identity() == Some("scope.kind");
            selection.retain(&mut self.conclusions, |item| match &item.scope {
                RequirementScope::Discussion => {
                    if kind {
                        Some("discussion")
                    } else {
                        None
                    }
                }
                RequirementScope::Requirement { requirement_id } => {
                    if kind {
                        Some("requirement")
                    } else {
                        Some(requirement_id)
                    }
                }
            });
        }
        for item in &mut self.conclusions {
            choose(
                selections,
                "conclusions.task_refs",
                &mut item.task_refs,
                |item| Some(item.id.as_str()),
            );
            choose(
                selections,
                "conclusions.correction_refs",
                &mut item.correction_refs,
                |item| Some(item.id.as_str()),
            );
        }
    }
}

impl CollectionContract for TaskPreviewEnvelope {
    fn collection_rules() -> &'static [CollectionRule<'static>] {
        rules![
            "preview.discussion_refs"=>"id",false;
            "preview.tasks"=>"candidate.id",false;
            "preview.tasks"=>"task_ref.id",false;
        ]
    }

    fn apply_selections(&mut self, selections: &Selections) {
        choose(
            selections,
            "preview.discussion_refs",
            &mut self.preview.discussion_refs,
            |reference| Some(reference.id.as_str()),
        );
        if let Some(selection) = selections.get("preview.tasks") {
            let candidate = selection.identity() == Some("candidate.id");
            selection.retain(&mut self.preview.tasks, |item| match item {
                TaskPlanItem::Create { candidate: record }
                | TaskPlanItem::Revise {
                    candidate: record, ..
                }
                | TaskPlanItem::Retire {
                    candidate: record, ..
                } if candidate => Some(record.id.as_str()),
                TaskPlanItem::Keep { task_ref } if !candidate => Some(task_ref.id.as_str()),
                _ => None,
            });
        }
    }
}

pub fn record_collection_rules(kind: RecordKind) -> &'static [CollectionRule<'static>] {
    match kind {
        RecordKind::Discussion=><RecordWithDerived<DiscussionRecord,DiscussionDerived> as CollectionContract>::collection_rules(),
        RecordKind::Task=><RecordWithDerived<TaskRecord,TaskDerived> as CollectionContract>::collection_rules(),
        RecordKind::Execution=>ExecutionRecord::collection_rules(),
        RecordKind::TaskAcceptance=>TaskAcceptanceRecord::collection_rules(),
        RecordKind::RequirementAcceptance=>RequirementAcceptanceRecord::collection_rules(),
        RecordKind::Correction=>&[],
    }
}

pub fn select_query_record(record: &mut QueryRecord, selections: &Selections) {
    match record {
        QueryRecord::Discussion(view) => view.apply_selections(selections),
        QueryRecord::Task(view) => view.apply_selections(selections),
        QueryRecord::Other(StoredRecord::Execution(record)) => record.apply_selections(selections),
        QueryRecord::Other(StoredRecord::TaskAcceptance(record)) => {
            record.apply_selections(selections)
        }
        QueryRecord::Other(StoredRecord::RequirementAcceptance(record)) => {
            record.apply_selections(selections)
        }
        QueryRecord::Other(_) => {}
    }
}
