//! Behaviour tests of the generated standard-schema contract surface.
use contract_core::model::{
    ArgumentAction, CommandArgument, CommandNode, ContractKind, ContractRecord, ContractValue,
    Example, ExclusiveGroup,
};
use contract_core::query::{self, ListScope};
use contract_core::schema::{SchemaDocument, StandardSchema};
use contract_core::{DomainResources, Registry};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Request {
    #[schemars(schema_with = "request_schema")]
    schema: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}
fn request_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant("demo-request")
}
fn record() -> ContractRecord {
    ContractRecord::for_type::<Request>("demo-request", ContractKind::SemanticRequest).unwrap()
}
fn argument(name: &str, flag: &str) -> CommandArgument {
    CommandArgument {
        name: name.into(),
        flags: vec![flag.into()],
        required: false,
        action: ArgumentAction::Set,
        choices: vec![],
        nargs_any: false,
        help: String::new(),
    }
}
fn command(name: &str) -> CommandNode {
    CommandNode {
        name: name.into(),
        help: format!("{name} help"),
        arguments: vec![],
        exclusive_groups: vec![],
        children: vec![],
        request_contract: None,
        response_contract: None,
        response_variants: BTreeMap::new(),
        preconditions: vec![],
        side_effects: String::new(),
    }
}
fn resources() -> DomainResources {
    let mut read = command("read");
    read.request_contract = Some("demo-request".into());
    let mut root = command("demo");
    root.children.push(read);
    DomainResources {
        domain: "demo".into(),
        root_commands: vec![root],
        contracts: vec![record()],
        examples: BTreeMap::from([(
            "demo-request".into(),
            BTreeMap::from([(
                "default".into(),
                Example {
                    valid: true,
                    example: value(r#"{"schema":"demo-request"}"#),
                },
            )]),
        )]),
    }
}
fn value(json: &str) -> ContractValue {
    serde_json::from_str(json).unwrap()
}
fn reason(result: Result<Registry, contract_core::ContractError>) -> &'static str {
    result.unwrap_err().reason()
}
fn schema(json: &str) -> SchemaDocument {
    SchemaDocument::from_generated(serde_json::from_str(json).unwrap()).unwrap()
}

#[test]
fn a_valid_registry_indexes_commands_contracts_and_examples() {
    let registry = Registry::build(resources()).unwrap();
    assert_eq!(registry.domain(), "demo");
    assert!(registry.command("demo read").is_some());
    assert_eq!(registry.root_commands().count(), 1);
    assert_eq!(registry.scenarios("demo-request"), ["default"]);
    let listed = query::list(&registry, ListScope::All, None);
    assert_eq!(
        listed
            .commands
            .iter()
            .map(|c| c.command.as_str())
            .collect::<Vec<_>>(),
        ["demo", "demo read"]
    );
    assert_eq!(listed.commands[1].description, "read help");
    assert_eq!(listed.contracts.len(), 1);
    assert!(
        query::list(&registry, ListScope::Contracts, None)
            .commands
            .is_empty()
    );
    assert!(
        query::list(&registry, ListScope::Commands, None)
            .contracts
            .is_empty()
    );
    assert!(
        query::list(&registry, ListScope::All, Some("missing"))
            .commands
            .is_empty()
    );
}
#[test]
fn duplicate_commands_and_contracts_are_rejected() {
    let mut r = resources();
    r.root_commands.push(command("demo"));
    assert_eq!(reason(Registry::build(r)), "duplicate_command_path");
    let mut r = resources();
    r.contracts.push(record());
    assert_eq!(reason(Registry::build(r)), "duplicate_contract_id");
}
#[test]
fn unknown_command_contract_links_are_rejected() {
    let mut r = resources();
    r.root_commands[0].request_contract = Some("missing".into());
    assert_eq!(reason(Registry::build(r)), "missing_command_contract");
}
#[test]
fn invalid_examples_and_unknown_example_contracts_are_rejected() {
    let mut r = resources();
    r.examples
        .get_mut("demo-request")
        .unwrap()
        .get_mut("default")
        .unwrap()
        .example = value(r#"{"schema":5}"#);
    assert_eq!(reason(Registry::build(r)), "invalid_contract_example");
    let mut r = resources();
    r.examples.insert("missing".into(), BTreeMap::new());
    assert_eq!(reason(Registry::build(r)), "example_unknown_contract");
}
#[test]
fn caller_constructible_is_limited_to_semantic_requests() {
    let mut r = resources();
    r.contracts[0].description.kind = ContractKind::Response;
    assert_eq!(
        reason(Registry::build(r)),
        "caller_constructible_requires_request"
    );
}
#[test]
fn invalid_argument_flags_groups_and_variants_are_rejected() {
    let mut r = resources();
    r.root_commands[0].arguments = vec![argument("a", "--same"), argument("b", "--same")];
    assert_eq!(reason(Registry::build(r)), "duplicate_flag");
    let mut r = resources();
    r.root_commands[0].exclusive_groups.push(ExclusiveGroup {
        members: vec!["a".into(), "b".into()],
        required: true,
    });
    assert_eq!(reason(Registry::build(r)), "unknown_group_member");
    let mut r = resources();
    r.root_commands[0]
        .response_variants
        .insert("--absent".into(), "demo-request".into());
    assert_eq!(reason(Registry::build(r)), "invalid_response_variant");
}
#[test]
fn clap_tree_matches_the_declared_command_tree() {
    let mut node = command("demo");
    node.arguments.push(argument("name", "--name"));
    let matches = contract_core::clap_tree::build(&node)
        .try_get_matches_from(["demo", "--name", "a"])
        .unwrap();
    assert_eq!(matches.get_one::<String>("name").unwrap(), "a");
}
#[test]
fn query_unknown_targets_have_stable_reasons() {
    let registry = Registry::build(resources()).unwrap();
    assert_eq!(
        query::describe_command(&registry, "missing")
            .unwrap_err()
            .reason(),
        "unknown_command"
    );
    assert_eq!(
        query::describe_contract(&registry, "missing")
            .unwrap_err()
            .reason(),
        "unknown_contract_id"
    );
}
#[test]
fn scaffold_refuses_generated_and_non_constructible_contracts() {
    for (kind, expected) in [
        (
            ContractKind::GeneratedRequest,
            "generated_request_not_caller_constructible",
        ),
        (ContractKind::Response, "contract_scaffold_requires_request"),
    ] {
        let mut r = resources();
        r.contracts[0].description.kind = kind;
        r.contracts[0].description.caller_constructible = false;
        let registry = Registry::build(r).unwrap();
        assert_eq!(
            query::scaffold_query(&registry, "demo-request", &[])
                .unwrap_err()
                .reason(),
            expected
        );
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Choice {
    A { value: String },
    B { count: u32 },
}
#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BranchRequest {
    #[schemars(schema_with = "branch_schema")]
    schema: String,
    selector: Choice,
}
fn branch_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    contract_core::schema::string_constant("branching")
}
fn branching() -> Registry {
    let mut r = resources();
    r.contracts = vec![
        ContractRecord::for_type::<BranchRequest>("branching", ContractKind::SemanticRequest)
            .unwrap(),
    ];
    r.examples.clear();
    r.root_commands[0].children.clear();
    Registry::build(r).unwrap()
}
#[test]
fn scaffold_follows_standard_refs_constants_and_selected_union_branch() {
    let _examples = [
        Choice::A {
            value: "text".into(),
        },
        Choice::B { count: 2 },
    ];
    let registry = branching();
    let scaffold = query::scaffold_query(&registry, "branching", &["/selector=a".into()]).unwrap();
    assert_eq!(
        scaffold.scaffold,
        value(r#"{"schema":"branching","selector":{"kind":"a","value":null}}"#)
    );
    assert_eq!(scaffold.unresolved_paths, ["/selector/value"]);
    let unresolved = query::scaffold_query(&registry, "branching", &[]).unwrap();
    assert_eq!(unresolved.unresolved_paths, ["/selector"]);
}
#[test]
fn scaffold_rejects_unknown_duplicate_and_invalid_branches() {
    let registry = branching();
    for (args, expected) in [
        (vec!["/selector=unknown".into()], "unknown_variant"),
        (vec!["/missing=a".into()], "invalid_branch"),
        (
            vec!["/selector=a".into(), "/selector=b".into()],
            "duplicate_branch",
        ),
        (vec!["/bad~escape=a".into()], "invalid_pointer"),
    ] {
        assert_eq!(
            query::scaffold_query(&registry, "branching", &args)
                .unwrap_err()
                .reason(),
            expected
        );
    }
}
#[test]
fn complete_description_contains_standard_schema_with_self_contained_definitions() {
    let data = query::describe_contract(&branching(), "branching").unwrap();
    let StandardSchema::Object(root) = data.schema.keywords() else {
        panic!("object schema");
    };
    assert!(root.definitions.contains_key("Choice"));
    assert!(root.properties.contains_key("selector"));
    let text = serde_json::to_string(&data).unwrap();
    assert!(
        text.contains("$defs") && text.contains("oneOf") && !text.contains("referenced_contracts")
    );
}
#[test]
fn unknown_references_in_unused_definitions_are_rejected() {
    let mut r = resources();
    r.examples.clear();
    r.contracts[0].schema = schema(r##"{"$defs":{"unused":{"$ref":"#/$defs/missing"}}}"##);
    assert_eq!(reason(Registry::build(r)), "missing_schema_definition");
}
#[test]
fn recursive_objects_are_legal_but_cyclic_aliases_are_not() {
    let mut r = resources();
    r.examples.clear();
    r.contracts[0].schema = schema(r##"{"type":"object","properties":{"child":{"$ref":"#"}}}"##);
    Registry::build(r).unwrap();
    let mut r = resources();
    r.examples.clear();
    r.contracts[0].schema = schema(
        r##"{"$ref":"#/$defs/A","$defs":{"A":{"$ref":"#/$defs/B"},"B":{"$ref":"#/$defs/A"}}}"##,
    );
    assert_eq!(reason(Registry::build(r)), "cyclic_schema_alias");
}
#[test]
fn standard_schema_checks_required_types_variants_nullability_and_unknown_fields() {
    let registry = branching();
    for json in [
        r#"{"schema":"branching","selector":{"kind":"a","value":"text"}}"#,
        r#"{"schema":"branching","selector":{"kind":"b","count":2}}"#,
    ] {
        contract_core::validation::validate_value(&registry, "branching", &value(json)).unwrap();
    }
    for json in [
        r#"{"selector":{"kind":"a","value":"text"}}"#,
        r#"{"schema":"wrong","selector":{"kind":"a","value":"text"}}"#,
        r#"{"schema":"branching","selector":{"kind":"a","value":null}}"#,
        r#"{"schema":"branching","selector":{"kind":"a","value":"text","extra":2}}"#,
        r#"{"schema":"branching","selector":{"kind":"b","count":-1}}"#,
        r#"{"schema":"branching","selector":{"kind":"other"}}"#,
    ] {
        assert!(
            contract_core::validation::validate_value(&registry, "branching", &value(json))
                .is_err(),
            "accepted {json}"
        );
    }
}
#[test]
fn schema_constraints_are_enforced_for_numbers_patterns_and_arrays() {
    let mut r = resources();
    r.examples.clear();
    r.contracts[0].schema = schema(
        r#"{"type":"object","required":["id","count","items"],"properties":{"id":{"type":"string","pattern":"^[A-Z]+$"},"count":{"type":"integer","minimum":1,"maximum":3},"items":{"type":"array","minItems":1,"uniqueItems":true,"items":{"type":"string"}}},"additionalProperties":false}"#,
    );
    let registry = Registry::build(r).unwrap();
    contract_core::validation::validate_value(
        &registry,
        "demo-request",
        &value(r#"{"id":"ABC","count":2,"items":["one"]}"#),
    )
    .unwrap();
    for json in [
        r#"{"id":"bad","count":2,"items":["one"]}"#,
        r#"{"id":"ABC","count":0,"items":["one"]}"#,
        r#"{"id":"ABC","count":4,"items":["one"]}"#,
        r#"{"id":"ABC","count":2,"items":[]}"#,
        r#"{"id":"ABC","count":2,"items":["one","one"]}"#,
    ] {
        assert!(
            contract_core::validation::validate_value(&registry, "demo-request", &value(json))
                .is_err()
        );
    }
}

impl contract_core::schema::ContractSchema for Request {}
impl contract_core::schema::ContractSchema for BranchRequest {}
