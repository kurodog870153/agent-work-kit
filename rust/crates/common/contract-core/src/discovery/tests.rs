use super::*;

fn source(id: &str, kind: DescriptionKind, json: &str) -> DiscoverySource {
    DiscoverySource::new(
        id,
        kind,
        serde_json::from_str::<SchemaDocument>(json).unwrap(),
    )
}

fn object_id<'a>(index: &'a DiscoveryIndex, contract: &str, field: &str) -> &'a str {
    index
        .contract(contract)
        .unwrap()
        .fields
        .as_ref()
        .unwrap()
        .iter()
        .find(|value| value.name == field)
        .unwrap()
        .shape
        .object_id
        .as_deref()
        .unwrap()
}

#[test]
fn derives_effective_input_and_output_from_serde() {
    /// Request with independently omittable and nullable properties.
    #[derive(Serialize, Deserialize, JsonSchema)]
    struct Example {
        /// Text which defaults to null when omitted.
        #[serde(default)]
        maybe: Option<String>,
        /// Values which default to an empty array.
        #[serde(default)]
        entries: Vec<bool>,
        /// Optional in Rust but serialized as a present property.
        present: Option<u32>,
    }

    let request = DiscoverySource::new(
        "input",
        DescriptionKind::Request,
        SchemaDocument::for_input::<Example>().unwrap(),
    );
    let response = DiscoverySource::new(
        "output",
        DescriptionKind::Response,
        SchemaDocument::for_type::<Example>().unwrap(),
    );
    let index = DiscoveryIndex::build(vec![request, response]).unwrap();
    let input = index.contract("input").unwrap().fields.as_ref().unwrap();
    let output = index.contract("output").unwrap().fields.as_ref().unwrap();
    let instance: Example = serde_json::from_str("{}").unwrap();
    let wire: BTreeMap<String, ContractValue> =
        serde_json::from_slice(&serde_json::to_vec(&instance).unwrap()).unwrap();
    for field in input {
        assert!(!field.required);
        if let Some(default) = &field.default {
            assert_eq!(&wire[&field.name], default);
        }
    }
    assert_eq!(input[0].default, Some(ContractValue::Array(vec![])));
    assert_eq!(
        input[0].shape.items.as_ref().unwrap().shape.value_type,
        ValueType::Boolean
    );
    assert_eq!(input[1].default, Some(ContractValue::Null));
    assert!(input[1].shape.nullable);
    assert_eq!(input[2].default, None);
    assert!(output[2].required && output[2].shape.nullable);
    let description = index.contract("input").unwrap();
    let round_trip: ContractDescription =
        serde_json::from_slice(&serde_json::to_vec(description).unwrap()).unwrap();
    assert_eq!(&round_trip, description);
}

#[test]
fn retains_object_defaults_and_typed_choices() {
    let input = source(
        "input",
        DescriptionKind::Request,
        r#"{
        "type":"object","description":"Settings for an operation.","properties":{
            "settings":{"type":"object","description":"Local settings.","default":{}},
            "count":{"type":["integer","null"],"description":"Requested count.","enum":[2,null]},
            "enabled":{"description":"Enables the operation.","const":true},
            "only_null":{"type":["string","null"],"description":"An explicit null value.","const":null},
            "unsigned":{"type":"integer","description":"A large integer.","const":18446744073709551615,"default":18446744073709551615}
        },"required":["count"]
    }"#,
    );
    let index = DiscoveryIndex::build(vec![input]).unwrap();
    let fields = index.contract("input").unwrap().fields.as_ref().unwrap();
    assert_eq!(
        fields[0].shape.choices,
        Some(vec![ScalarLiteral::Integer(2)])
    );
    assert!(fields[0].required && fields[0].shape.nullable);
    assert_eq!(
        fields[1].shape.choices,
        Some(vec![ScalarLiteral::Boolean(true)])
    );
    assert_eq!(fields[2].shape.value_type, ValueType::Null);
    assert!(fields[2].shape.nullable);
    assert_eq!(fields[2].shape.choices, None);
    assert_eq!(
        fields[3].default,
        Some(ContractValue::Object(BTreeMap::new()))
    );
    assert_eq!(fields[4].default, Some(ContractValue::Unsigned(u64::MAX)));
    assert_eq!(
        fields[4].shape.choices,
        Some(vec![ScalarLiteral::Unsigned(u64::MAX)])
    );
}

fn tree(id: &str, value_type: &str, parent: &str) -> DiscoverySource {
    source(id, DescriptionKind::Response, &r##"{
        "title":"PARENT","description":"Root containing a tree.","type":"object",
        "properties":{"tree":{"$ref":"#/$defs/Tree"}},
        "$defs":{
            "Tree":{"description":"A node in the tree.","type":"object","properties":{
                "next":{"description":"Child node.","anyOf":[{"$ref":"#/$defs/Tree"},{"type":"null"}]},
                "value":{"$ref":"#/$defs/Value"}
            }},
            "Value":{"description":"Value stored by the node.","type":"TYPE"}
        }
    }"##.replace("TYPE", value_type).replace("PARENT", parent))
}

#[test]
fn resolves_recursive_ids_and_collisions_deterministically() {
    let build = |reverse: bool| {
        let mut sources = vec![
            tree("a", "string", "First"),
            tree("b", "number", "Second"),
            tree("c", "number", "Second"),
            tree("d", "boolean", "Second"),
        ];
        if reverse {
            sources.reverse();
        }
        DiscoveryIndex::build(sources).unwrap()
    };
    let first = build(false);
    let second = build(true);
    assert_eq!(first.contracts, second.contracts);
    assert_eq!(first.objects, second.objects);
    assert_eq!(object_id(&first, "a", "tree"), "Tree");
    assert_eq!(object_id(&first, "b", "tree"), "Second.Tree");
    assert_eq!(object_id(&first, "c", "tree"), "Second.Tree");
    assert_eq!(object_id(&first, "d", "tree"), "d.Tree");
    for object in first.objects.values() {
        assert_eq!(
            object.fields[0].shape.object_id.as_deref(),
            Some(object.object_id.as_str())
        );
        assert!(object.fields[0].shape.nullable);
    }
    assert_eq!(
        first.object("missing").unwrap_err().reason(),
        "unknown_object_id"
    );
    assert_eq!(
        first.contract("missing").unwrap_err().reason(),
        "unknown_contract_id"
    );
}

#[test]
fn derives_tagged_constraints_and_schema_dispatch() {
    /// Operation selected by its action.
    #[derive(Serialize, JsonSchema)]
    #[serde(tag = "action", rename_all = "snake_case")]
    enum Operation {
        Open {
            /// Path to open.
            path: String,
        },
        Close,
    }

    let operation = Operation::Open {
        path: "input".into(),
    };
    assert_eq!(
        serde_json::to_string(&operation).unwrap(),
        r#"{"action":"open","path":"input"}"#
    );
    assert_eq!(
        serde_json::to_string(&Operation::Close).unwrap(),
        r#"{"action":"close"}"#
    );
    let request = DiscoverySource::new(
        "operation",
        DescriptionKind::Request,
        SchemaDocument::for_type::<Operation>().unwrap(),
    );
    let index = DiscoveryIndex::build(vec![request]).unwrap();
    let root = index.contract("operation").unwrap();
    assert_eq!(root.constraints.len(), 2);
    let fields = root.fields.as_ref().unwrap();
    assert_eq!(fields[0].shape.choices.as_ref().unwrap().len(), 2);
    assert!(fields[0].required);
    assert!(!fields[1].required);

    let query = || {
        source(
            "repair",
            DescriptionKind::Request,
            r##"{
        "description":"Record input for repair.","type":"object","properties":{
            "record":{"description":"Record to inspect.","anyOf":[{"$ref":"#/$defs/Record"}]}
        },"$defs":{
            "Record":{"type":"object","properties":{"schema":{"const":"artifact","description":"Record schema ID."}},"required":["schema"]}
        }
    }"##,
        )
    };
    let target = source(
        "artifact",
        DescriptionKind::Artifact,
        r#"{
        "type":"object","description":"An inspectable record.","properties":{
            "schema":{"const":"artifact","description":"Record schema ID."}
        },"required":["schema"]
    }"#,
    );
    assert!(DiscoveryIndex::build(vec![query()]).is_err());
    let index = DiscoveryIndex::build(vec![query(), target]).unwrap();
    let field = &index.contract("repair").unwrap().fields.as_ref().unwrap()[0];
    assert_eq!(field.shape.object_id, None);
    assert!(field.description.contains("describe --contract"));
    assert!(field.description.contains("artifact"));
}

#[test]
fn self_description_resolves_all_references_and_limits_json() {
    let sources =
        DiscoverySource::description_responses("describe-contract", "describe-object").unwrap();
    let index = DiscoveryIndex::build(Vec::from(sources)).unwrap();
    let fields = index
        .objects
        .values()
        .flat_map(|object| &object.fields)
        .chain(
            index
                .contracts
                .values()
                .flat_map(|contract| contract.fields.iter().flatten()),
        );
    let mut json_fields = BTreeSet::new();
    for field in fields {
        let mut shape = &field.shape;
        loop {
            if let Some(id) = &shape.object_id {
                index.object(id).unwrap();
            }
            if shape.value_type == ValueType::Json {
                json_fields.insert(field.name.as_str());
            }
            match &shape.items {
                Some(items) => shape = &items.shape,
                None => break,
            }
        }
    }
    assert_eq!(json_fields, BTreeSet::from(["choices", "default"]));
    for description in index.contracts.values() {
        let wire = serde_json::to_string(description).unwrap();
        for keyword in ["$defs", "$ref", "oneOf", "anyOf"] {
            assert!(!wire.contains(keyword));
        }
    }
    let business = source(
        "business",
        DescriptionKind::Response,
        r#"{
        "description":"Business payload.","format":"contract-metadata-value"
    }"#,
    );
    assert!(DiscoveryIndex::build(vec![business]).is_err());
}

#[test]
fn rejects_unsupported_shapes_and_invalid_references() {
    for schema in [
        r#"{"description":"A map.","type":"object","additionalProperties":{"type":"string"}}"#,
        r#"{"description":"Mixed value.","type":["string","boolean"]}"#,
        r##"{"description":"Missing value.","$ref":"#/$defs/Missing"}"##,
        r#"{"description":"An array with no item contract.","type":"array"}"#,
        r#"{"description":"String with a contradictory constant.","type":"string","const":false}"#,
        r#"{"type":"string"}"#,
    ] {
        assert!(
            DiscoveryIndex::build(vec![source("invalid", DescriptionKind::Response, schema)])
                .is_err(),
            "{schema}"
        );
    }
}

#[test]
fn array_and_scalar_roots_omit_fields() {
    let index = DiscoveryIndex::build(vec![
        DiscoverySource::new(
            "rows",
            DescriptionKind::Response,
            SchemaDocument::for_type::<Vec<Vec<String>>>().unwrap(),
        )
        .with_description("Rows of text values."),
        DiscoverySource::new(
            "flag",
            DescriptionKind::Response,
            SchemaDocument::for_type::<bool>().unwrap(),
        )
        .with_description("Whether the check passed."),
    ])
    .unwrap();
    let rows = index.contract("rows").unwrap();
    assert_eq!(rows.shape.value_type, ValueType::Array);
    assert!(rows.fields.is_none());
    let row = rows.shape.items.as_ref().unwrap();
    assert_eq!(row.shape.value_type, ValueType::Array);
    assert_eq!(
        row.shape.items.as_ref().unwrap().shape.value_type,
        ValueType::String
    );
    let wire = serde_json::to_string(rows).unwrap();
    for omitted in ["fields", "required", "name", "default"] {
        assert!(!wire.contains(omitted));
    }
    let flag = index.contract("flag").unwrap();
    assert_eq!(flag.shape.value_type, ValueType::Boolean);
    assert!(flag.fields.is_none() && flag.shape.items.is_none());
}
