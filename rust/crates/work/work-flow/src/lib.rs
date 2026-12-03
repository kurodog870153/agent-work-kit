//! Work domain use-case orchestration.
//!
//! Flow composes Feature use cases behind typed requests and responses. The
//! public contracts belong to `work-model`, the command tree to `work-cli`.

mod query;
mod repair;
pub use query::{record_get, record_list};
mod run;
pub use repair::{record_seal, record_validate};
pub use run::{
    correction_apply, correction_preview, discussion_create, discussion_round, execution_record,
    requirement_acceptance_record, status, task_acceptance_record, task_complete,
    task_preview_apply, task_preview_get, task_preview_list, task_preview_save,
};
