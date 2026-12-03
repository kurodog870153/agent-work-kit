//! Use cases the Work CLI exposes. Each delegates to exactly one Feature use case.

use work_feature::RecordStore;
use work_model::{
    CORRECTION_PREVIEW_RESPONSE, CorrectionApplyRequest, CorrectionDraftRequest,
    CorrectionPreviewData, DiscussionCreateRequest, DiscussionRoundRequest, ExecutionRecordRequest,
    RecordRef, RequirementAcceptanceRecordRequest, STATUS_RESPONSE, StatusData,
    TASK_PREVIEW_APPLY_RESPONSE, TASK_PREVIEW_SAVE_RESPONSE, TaskAcceptanceRecordRequest,
    TaskCompleteRequest, TaskPreviewApplyData, TaskPreviewApplyRequest, TaskPreviewSaveData,
    TaskPreviewSaveRequest, WRITE_RESPONSE, WorkError, WriteData,
};

fn written(reference: RecordRef) -> WriteData {
    WriteData {
        schema: WRITE_RESPONSE,
        kind: reference.kind,
        id: reference.id,
        version: reference.version,
    }
}

pub fn discussion_create(
    store: &impl RecordStore,
    request: DiscussionCreateRequest,
) -> Result<WriteData, WorkError> {
    work_feature::create_discussion(store, request).map(written)
}

pub fn discussion_round(
    store: &impl RecordStore,
    request: DiscussionRoundRequest,
) -> Result<WriteData, WorkError> {
    work_feature::discussion_round(store, request).map(written)
}

pub fn status(store: &impl RecordStore) -> Result<StatusData, WorkError> {
    Ok(StatusData {
        schema: STATUS_RESPONSE,
        records: work_feature::status(store)?,
    })
}

pub fn correction_preview(
    store: &impl RecordStore,
    draft: CorrectionDraftRequest,
) -> Result<CorrectionPreviewData, WorkError> {
    let (candidate, reviewed_target_version) = work_feature::correction_preview(store, draft)?;
    Ok(CorrectionPreviewData {
        schema: CORRECTION_PREVIEW_RESPONSE,
        candidate,
        reviewed_target_version,
    })
}

pub fn correction_apply(
    store: &impl RecordStore,
    request: CorrectionApplyRequest,
) -> Result<WriteData, WorkError> {
    work_feature::correction_apply(store, request).map(written)
}

pub fn task_preview_save(
    store: &impl RecordStore,
    request: TaskPreviewSaveRequest,
) -> Result<TaskPreviewSaveData, WorkError> {
    Ok(TaskPreviewSaveData {
        schema: TASK_PREVIEW_SAVE_RESPONSE,
        envelope: work_feature::task_preview_save(store, request)?,
    })
}

pub fn task_preview_apply(
    store: &impl RecordStore,
    request: TaskPreviewApplyRequest,
) -> Result<TaskPreviewApplyData, WorkError> {
    Ok(TaskPreviewApplyData {
        schema: TASK_PREVIEW_APPLY_RESPONSE,
        records: work_feature::task_preview_apply(store, request)?,
    })
}

pub fn task_preview_list(
    store: &impl RecordStore,
) -> Result<work_model::RecordListData, WorkError> {
    work_feature::task_preview_list(store)
}

pub fn task_preview_get(
    store: &impl RecordStore,
    request: work_model::TaskPreviewGetRequest,
) -> Result<work_model::TaskPreviewGetData, WorkError> {
    work_feature::task_preview_get(store, request)
}

pub fn task_complete(
    store: &impl RecordStore,
    request: TaskCompleteRequest,
) -> Result<WriteData, WorkError> {
    work_feature::complete_task(store, request).map(written)
}

pub fn execution_record(
    store: &impl RecordStore,
    request: ExecutionRecordRequest,
) -> Result<WriteData, WorkError> {
    work_feature::record_execution(store, request).map(written)
}

pub fn task_acceptance_record(
    store: &impl RecordStore,
    request: TaskAcceptanceRecordRequest,
) -> Result<WriteData, WorkError> {
    work_feature::record_task_acceptance(store, request).map(written)
}

pub fn requirement_acceptance_record(
    store: &impl RecordStore,
    request: RequirementAcceptanceRecordRequest,
) -> Result<WriteData, WorkError> {
    work_feature::record_requirement_acceptance(store, request).map(written)
}
