//! Work domain use cases, decisions and the ports they need.
//!
//! Business rules live here; external capability is reached only through a
//! port declared in this crate.

mod port;
mod query;
mod repair;
pub use query::{get_records, list_record_ids, status};
pub use repair::{seal_record, validate_record};
mod task;
mod usecase;

pub use port::{Precondition, RecordStore, StoredRecord};
pub use usecase::{correction_apply, correction_preview, create_discussion, discussion_round};

pub use task::{
    complete_task, record_execution, record_requirement_acceptance, record_task_acceptance,
    task_preview_apply, task_preview_get, task_preview_list, task_preview_save,
};

#[cfg(test)]
mod memory;
