//! Behaviour tests of the generated standard-schema contract surface.
use contract_core::model::{
    ArgumentAction, CommandArgument, CommandNode, ContractKind, ContractRecord, ContractValue,
    ExclusiveGroup,
};
use contract_core::query;
use contract_core::schema::{SchemaDocument, StandardSchema};
use contract_core::{DomainResources, Registry};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Request {
    #[schemars(schema_with = "request_schema")]
    /// Request schema identifier.
    schema: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Optional note.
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
        default: None,
        help: String::new(),
    }
}
fn command(name: &str) -> CommandNode {
    CommandNode {
        read_only: true,
        name: name.into(),
        help: format!("{name} help"),
        arguments: vec![],
        exclusive_groups: vec![],
        constraints: vec![],
        children: vec![],
        request_contract: None,
        response_contract: None,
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
        root_commands: vec![root],
        contracts: vec![record()],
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
fn discovery_lists_only_executable_commands() {
    let registry = Registry::build(resources()).unwrap();
    let listed = query::list_commands(&registry);
    assert_eq!(listed.commands.len(), 1);
    assert_eq!(listed.commands[0].command, "demo read");
    assert_eq!(listed.commands[0].description, "read help");
    assert_eq!(
        query::describe_leaf(&registry, "demo read")
            .unwrap()
            .request_contract
            .as_deref(),
        Some("demo-request")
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
}
#[test]
fn registry_rejects_arguments_without_flags_for_every_action() {
    for action in [
        ArgumentAction::Set,
        ArgumentAction::SetTrue,
        ArgumentAction::Append,
    ] {
        let mut domain = resources();
        let mut arg = argument("input", "--input");
        arg.flags.clear();
        arg.action = action;
        domain.root_commands[0].children[0].arguments.push(arg);
        let error = match Registry::build(domain) {
            Err(error) => error,
            Ok(registry) => panic!(
                "Accepted a flagless {action:?} argument: {:?}",
                query::describe_leaf(&registry, "demo read")
            ),
        };
        assert_eq!(error.reason(), "missing_argument_flag");
        assert!(error.to_string().contains("demo read: input"));
    }
}

#[test]
fn clap_tree_matches_the_declared_command_tree() {
    use contract_core::payload::LeafArgumentType;

    let mut domain = resources();
    let mut verbose = argument("verbose", "--verbose");
    verbose.action = ArgumentAction::SetTrue;
    let mut tag = argument("tag", "--tag");
    tag.action = ArgumentAction::Append;
    let root = &mut domain.root_commands[0];
    root.children[0].arguments = vec![argument("name", "--name"), verbose, tag];
    let matches = contract_core::clap_tree::build(root)
        .try_get_matches_from([
            "demo",
            "read",
            "--name",
            "a",
            "--verbose",
            "--tag",
            "b",
            "--tag",
            "c",
        ])
        .unwrap();
    let matches = matches.subcommand_matches("read").unwrap();
    assert_eq!(matches.get_one::<String>("name").unwrap(), "a");
    assert!(matches.get_flag("verbose"));
    assert_eq!(
        matches
            .get_many::<String>("tag")
            .unwrap()
            .collect::<Vec<_>>(),
        ["b", "c"]
    );

    let registry = Registry::build(domain).unwrap();
    let description = query::describe_leaf(&registry, "demo read").unwrap();
    let [name, verbose, tag] = description.arguments.as_slice() else {
        panic!("Expected exactly three arguments");
    };
    assert_eq!(name.name, "--name");
    assert!(matches!(name.value_type, LeafArgumentType::String));
    assert_eq!(verbose.name, "--verbose");
    assert!(matches!(verbose.value_type, LeafArgumentType::Flag));
    assert_eq!(tag.name, "--tag");
    assert!(matches!(tag.value_type, LeafArgumentType::Repeatable));
}

#[test]
fn typed_contract_links_reuse_one_model_and_reject_a_different_model_with_the_same_id() {
    use contract_core::model::{ContractLink, PublicContract};

    #[derive(schemars::JsonSchema)]
    struct First;
    #[derive(schemars::JsonSchema)]
    struct Second;
    impl contract_core::schema::ContractSchema for First {}
    impl contract_core::schema::ContractSchema for Second {}
    impl PublicContract for First {
        const ID: &'static str = "demo-response";
        const KIND: ContractKind = ContractKind::Response;
    }
    impl PublicContract for Second {
        const ID: &'static str = First::ID;
        const KIND: ContractKind = ContractKind::Response;
    }

    let first = ContractLink::of::<First>();
    let second = ContractLink::of::<Second>();
    assert_eq!(ContractLink::collect([first, first]).unwrap().len(), 1);
    for links in [[first, second], [second, first]] {
        assert_eq!(
            ContractLink::collect(links).unwrap_err().reason(),
            "duplicate_contract_id"
        );
    }
}
#[test]
fn query_unknown_targets_have_stable_reasons() {
    let registry = Registry::build(resources()).unwrap();
    assert_eq!(
        query::describe_leaf(&registry, "missing")
            .unwrap_err()
            .reason(),
        "unknown_command"
    );
    assert_eq!(
        registry
            .discovery()
            .unwrap()
            .contract("missing")
            .unwrap_err()
            .reason(),
        "unknown_contract_id"
    );
}
#[allow(dead_code)]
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
    r.root_commands[0].children.clear();
    Registry::build(r).unwrap()
}
#[test]
fn complete_description_contains_standard_schema_with_self_contained_definitions() {
    let registry = branching();
    let data = registry.contract("branching").unwrap();
    let StandardSchema::Object(root) = data.schema.keywords() else {
        panic!("object schema");
    };
    assert!(root.definitions.contains_key("Choice"));
    assert!(root.properties.contains_key("selector"));
    let text = serde_json::to_string(&data.schema).unwrap();
    assert!(
        text.contains("$defs") && text.contains("oneOf") && !text.contains("referenced_contracts")
    );
}
#[test]
fn unknown_references_in_unused_definitions_are_rejected() {
    let mut r = resources();
    r.contracts[0].schema = schema(r##"{"$defs":{"unused":{"$ref":"#/$defs/missing"}}}"##);
    assert_eq!(reason(Registry::build(r)), "missing_schema_definition");
}
#[test]
fn recursive_objects_are_legal_but_cyclic_aliases_are_not() {
    let mut r = resources();
    r.contracts[0].schema = schema(r##"{"type":"object","properties":{"child":{"$ref":"#"}}}"##);
    Registry::build(r).unwrap();
    let mut r = resources();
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
