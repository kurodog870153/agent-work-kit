//! Domain-owned contract IDs and schemas generated from their Rust models.

use crate::*;
use contract_core::model::ContractKind;

pub const DOMAIN: &str = "skill";
pub const ERROR_RESPONSE: &str = "skill-error-response";

pub const RESOLVE_REQUEST: &str = "skill-resolve-request";
pub const DISCOVER_RESPONSE: &str = "skill-discover-response";
pub const RESOLVE_RESPONSE: &str = "skill-resolve-response";
pub const SWITCH_RESPONSE: &str = "skill-switch-response";
pub const VALIDATE_RESPONSE: &str = "skill-validate-response";

pub(crate) fn schema_request_dto(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant(RESOLVE_REQUEST)
}

impl contract_core::model::PublicContract for ErrorData {
    const ID: &'static str = ERROR_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for RequestDto {
    const ID: &'static str = RESOLVE_REQUEST;
    const KIND: ContractKind = ContractKind::SemanticRequest;
}

impl contract_core::model::PublicContract for DiscoverData {
    const ID: &'static str = DISCOVER_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for ResolveData {
    const ID: &'static str = RESOLVE_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for SwitchData {
    const ID: &'static str = SWITCH_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::model::PublicContract for ValidateData {
    const ID: &'static str = VALIDATE_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl contract_core::schema::ContractSchema for DiscoverData {}
impl contract_core::schema::ContractSchema for RequestDto {}
impl contract_core::schema::ContractSchema for ResolveData {}
impl contract_core::schema::ContractSchema for SwitchData {}
impl contract_core::schema::ContractSchema for ValidateData {}
