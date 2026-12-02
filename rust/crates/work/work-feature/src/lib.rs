//! Work domain use cases, decisions and the ports they need.
//!
//! Business rules live here; external capability is reached only through a
//! port declared in this crate.

mod port;
mod repair;
pub use repair::{seal_record, validate_record};
mod task;
mod usecase;

pub use port::{Precondition, RecordStore, StoredRecord};
pub use usecase::{
    ProgressView, correction_apply, correction_preview, corrections_for, create_discussion,
    discussion_history, discussion_item, discussion_round, show_discussion, show_progress, status,
};

pub use task::{
    PlanningContextView, PreviewContextView, RequirementContextView, TaskContextView, TraceView,
    complete_task, planning_context, preview_context, record_execution,
    record_requirement_acceptance, record_task_acceptance, requirement_context, show_execution,
    show_requirement_acceptance, show_task, show_task_acceptance, task_apply, task_context,
    task_plan, task_preview, task_preview_show, trace,
};

#[cfg(test)]
mod memory;
