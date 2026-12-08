//! Query response assembly; selection and store decisions stay in Feature.

use work_feature::RecordStore;
use work_model::{RecordGetData, RecordGetRequest, RecordListData, RecordListRequest, WorkError};

pub fn record_get(
    store: &impl RecordStore,
    request: RecordGetRequest,
) -> Result<RecordGetData, WorkError> {
    let records = work_feature::get_records(store, &request)?;
    Ok(RecordGetData {
        records,
        projection: request.projection,
    })
}

pub fn record_list(
    store: &impl RecordStore,
    request: RecordListRequest,
) -> Result<RecordListData, WorkError> {
    let ids = work_feature::list_record_ids(store, &request)?;
    Ok(RecordListData { ids })
}
