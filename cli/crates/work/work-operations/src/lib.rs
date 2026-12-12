//! Work domain operations: pure rules and derived computations.
//!
//! Nothing here touches storage, clocks, the file system or the environment.

mod codec;
mod correction;
mod digest;
mod discussion;
mod repair;
mod task;

pub use codec::{decode, encode, record_digest, seal, unseal};
pub use correction::new_correction;
pub use digest::{approval_digest, digest, preview_digest_matches, preview_generation_digest};
pub use discussion::{apply_round, new_discussion};
pub use repair::{seal_record, validate_record};
pub use task::{
    add_attempt, append_requirement_acceptance, append_task_acceptance, check_record_refs,
    complete_task, completion_blockers, criterion_states, new_execution,
    new_requirement_acceptance, new_task, new_task_acceptance, requirement_state, retire_task,
    revise_task, scoped_requirement_state, validate_candidate, validate_task_graph,
};
