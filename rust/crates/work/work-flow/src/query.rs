//! Query response assembly; selection and store decisions stay in Feature.

use work_feature::RecordStore;
use work_model::{
    RecordGetData, RecordGetRequest, RecordListData, RecordListRequest, WorkError, query_error,
    record_query_schema,
};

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
    let fields = record_query_schema(request.kind)?
        .fields()
        .map_err(query_error)?;
    Ok(RecordListData {
        ids,
        catalog: work_model::FieldCatalog { fields },
    })
}
