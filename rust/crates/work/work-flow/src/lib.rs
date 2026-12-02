//! Work domain use-case orchestration.
//!
//! Flow composes Feature use cases behind typed requests and responses. The
//! public contracts belong to `work-model`, the command tree to `work-cli`.

mod repair;
mod run;
pub use repair::{record_seal, record_validate};
pub use run::{
    correction_apply, correction_list, correction_preview, discussion_create, discussion_history,
    discussion_item, discussion_progress, discussion_round, discussion_show, execution_record,
    execution_show, planning_context, preview_context, requirement_acceptance_record,
    requirement_acceptance_show, requirement_context, status, task_acceptance_record,
    task_acceptance_show, task_apply, task_complete, task_context, task_plan, task_preview,
    task_preview_show, task_show, trace,
};
