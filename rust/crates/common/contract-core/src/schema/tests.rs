use super::*;

#[derive(Serialize, JsonSchema)]
struct CommonFields {
    /// Stable record identifier.
    id: String,
}

#[derive(Serialize, JsonSchema)]
struct DomainRecord {
    #[serde(flatten)]
    common: CommonFields,
    /// Optional domain title.
    title: Option<String>,
    items: Vec<Item>,
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Item {
    Named { name: String },
    Count { count: u32 },
}

impl ContractSchema for DomainRecord {}

fn object(schema: &StandardSchema) -> &SchemaKeywords {
    match schema {
        StandardSchema::Object(object) => object,
        StandardSchema::Boolean(_) => panic!("expected object schema"),
    }
}

#[test]
fn composition_and_domain_trait_preserve_standard_schema_and_comments() {
    let document = DomainRecord::contract_schema().unwrap();
    let root = object(document.keywords());
    assert!(root.required.contains("id"));
    assert!(!root.properties.contains_key("common"));
    assert_eq!(
        object(&root.properties["id"]).description.as_deref(),
        Some("Stable record identifier.")
    );
    assert!(matches!(
        object(&root.properties["title"]).instance_types,
        Some(InstanceTypes::Many(ref types)) if types.contains(&InstanceType::Null)
    ));
    let item_schema = object(&root.properties["items"]);
    let reference = object(item_schema.items.as_ref().unwrap())
        .reference
        .as_deref()
        .unwrap();
    assert_eq!(reference, "#/$defs/Item");
    let item = object(&root.definitions["Item"]);
    assert_eq!(item.one_of.len(), 2);
    assert_eq!(
        object(&object(&item.one_of[0]).properties["kind"]).constant,
        Some(ScalarLiteral::String("named".to_owned()))
    );
    // The inspection view is not serialized as a new or reduced schema.
    let actual = serde_json::to_string(&document).unwrap();
    let expected = schemars::generate::SchemaSettings::default()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<DomainRecord>();
    assert_eq!(actual, serde_json::to_string(&expected).unwrap());
    let value = DomainRecord {
        common: CommonFields { id: "T01".into() },
        title: None,
        items: vec![Item::Named { name: "one".into() }, Item::Count { count: 2 }],
    };
    assert_eq!(
        serde_json::to_string(&value).unwrap(),
        r#"{"id":"T01","title":null,"items":[{"kind":"named","name":"one"},{"kind":"count","count":2}]}"#
    );
}

#[test]
fn null_constant_is_distinct_from_absent_constant() {
    let present: SchemaKeywords = serde_json::from_str(r#"{"const":null}"#).unwrap();
    let absent: SchemaKeywords = serde_json::from_str("{}").unwrap();
    assert_eq!(present.constant, Some(ScalarLiteral::Null));
    assert_eq!(absent.constant, None);
}

#[test]
fn unsupported_keywords_and_structured_constants_fail_inspection() {
    for input in [
        r#"{"unknownKeyword":true}"#,
        r#"{"const":{"id":"T01"}}"#,
        r#"{"enum":[{"id":"T01"}]}"#,
    ] {
        assert!(serde_json::from_str::<SchemaKeywords>(input).is_err());
    }
}

#[test]
fn fields_follow_references_arrays_and_variants_without_expanding_map_keys() {
    let fields = DomainRecord::contract_schema().unwrap().fields().unwrap();
    assert_eq!(
        fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        [
            "id",
            "items",
            "items.count",
            "items.kind",
            "items.name",
            "title"
        ]
    );
    assert_eq!(fields[0].description, "Stable record identifier.");
    assert_eq!(fields[5].description, "Optional domain title.");
}

#[derive(Serialize, JsonSchema)]
struct Recursive {
    id: String,
    children: Vec<Recursive>,
}

#[test]
fn recursive_schema_discovery_terminates() {
    let fields = SchemaDocument::for_type::<Recursive>()
        .unwrap()
        .fields()
        .unwrap();
    assert!(fields.iter().any(|field| field.name == "id"));
    assert!(fields.len() < 10);
}

#[test]
fn projected_response_schema_requires_identity_but_accepts_partial_variant_fields() {
    use crate::model::ContractValue;

    let schema = SchemaDocument::for_projected_array::<DomainRecord>(&["id"]).unwrap();
    schema.validate_structure().unwrap();
    for json in [
        r#"[{"id":"T01"}]"#,
        r#"[{"id":"T01","items":[{}, {"count":2}]}]"#,
        r#"[{"id":"T01","title":null,"items":[]}]"#,
    ] {
        let value: ContractValue = serde_json::from_str(json).unwrap();
        assert!(schema.matches(&value), "rejected {json}");
    }
    for json in [
        r#"[{}]"#,
        r#"[{"id":2}]"#,
        r#"[{"id":"T01","items":[{"count":"bad"}]}]"#,
    ] {
        let value: ContractValue = serde_json::from_str(json).unwrap();
        assert!(!schema.matches(&value), "accepted {json}");
    }
}
