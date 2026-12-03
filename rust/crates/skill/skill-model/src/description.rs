//! Domain-owned contract IDs and schemas generated from their Rust models.

use crate::*;
use contract_core::{
    ContractResult,
    model::{ContractKind, ContractRecord},
};

pub const DOMAIN: &str = "skill";

pub const RESOLVE_REQUEST: &str = "skill-resolve-request";
pub const DISCOVER_RESPONSE: &str = "skill-discover-response";
pub const RESOLVE_RESPONSE: &str = "skill-resolve-response";
pub const SWITCH_RESPONSE: &str = "skill-switch-response";
pub const VALIDATE_RESPONSE: &str = "skill-validate-response";

pub(crate) fn schema_request_dto(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(RESOLVE_REQUEST)
}

pub(crate) fn schema_discover_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(DISCOVER_RESPONSE)
}

pub(crate) fn schema_resolve_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(RESOLVE_RESPONSE)
}

pub(crate) fn schema_switch_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(SWITCH_RESPONSE)
}

pub(crate) fn schema_validate_data(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(VALIDATE_RESPONSE)
}

/// Generate every current public contract from its actual model.
pub fn contract_records() -> ContractResult<Vec<ContractRecord>> {
    Ok(vec![
        ContractRecord::for_type::<contract_core::schema::ErrorEnvelope<ErrorData>>(
            "skill-error-response",
            ContractKind::Envelope,
        )?,
        ContractRecord::for_type::<RequestDto>(RESOLVE_REQUEST, ContractKind::SemanticRequest)?,
        ContractRecord::for_type::<DiscoverData>(DISCOVER_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<ResolveData>(RESOLVE_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<SwitchData>(SWITCH_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<ValidateData>(VALIDATE_RESPONSE, ContractKind::Response)?,
    ])
}

impl contract_core::schema::ContractSchema for DiscoverData {}
impl contract_core::schema::ContractSchema for RequestDto {}
impl contract_core::schema::ContractSchema for ResolveData {}
impl contract_core::schema::ContractSchema for SwitchData {}
impl contract_core::schema::ContractSchema for ValidateData {}
