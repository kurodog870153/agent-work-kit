use super::*;
use schemars::JsonSchema;

#[derive(Serialize, JsonSchema)]
struct Identity {
    id: String,
    version: u32,
}

#[derive(Serialize, JsonSchema)]
struct Item {
    id: String,
    text: String,
}

#[derive(Serialize, JsonSchema)]
struct Record {
    #[serde(flatten)]
    identity: Identity,
    title: String,
    items: Vec<Item>,
    optional: Option<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    omitted: Option<Item>,
    derived: Option<Item>,
}

fn record() -> Record {
    Record {
        identity: Identity {
            id: "T01".into(),
            version: 2,
        },
        title: "Title".into(),
        items: vec![
            Item {
                id: "R01".into(),
                text: "First".into(),
            },
            Item {
                id: "R02".into(),
                text: "Second".into(),
            },
        ],
        optional: None,
        omitted: None,
        derived: Some(Item {
            id: "D01".into(),
            text: "Derived".into(),
        }),
    }
}

fn project(fields: &str) -> ContractResult<String> {
    let schema = SchemaDocument::for_type::<Record>()?;
    let projection =
        FieldProjection::parse_root(&schema, fields, &["id", "version"], &["derived"])?;
    serde_json::to_string(&projection.project(&record()))
        .map_err(|error| ContractError::new("serialize", error.to_string()))
}

#[test]
fn projects_flattened_identity_nested_arrays_and_optional_objects() {
    assert_eq!(
        project("items,optional,omitted").unwrap(),
        r#"{"id":"T01","version":2,"items":[{"id":"R01","text":"First"},{"id":"R02","text":"Second"}],"optional":null}"#
    );
}

#[test]
fn all_excludes_derived_but_explicit_selection_keeps_whole_value() {
    let all = project("all").unwrap();
    assert!(!all.contains("derived"));
    assert!(all.contains("Title") && all.contains("First") && all.contains("R02"));
    assert_eq!(
        project("items").unwrap(),
        r#"{"id":"T01","version":2,"items":[{"id":"R01","text":"First"},{"id":"R02","text":"Second"}]}"#
    );
    assert_eq!(
        project("derived").unwrap(),
        r#"{"id":"T01","version":2,"derived":{"id":"D01","text":"Derived"}}"#
    );
}

#[test]
fn rejects_the_entire_projection_before_serializing_unknown_paths() {
    for fields in [
        "",
        "title,",
        "title,all",
        "all,title",
        "items.0.id",
        "items.*.id",
        "items.text",
        "items[id=R01]",
        "title,unknown",
        "title.text",
        "items..id",
        " items",
    ] {
        assert!(project(fields).is_err(), "accepted {fields}");
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Variant {
    Named { id: String, text: String },
    Count { id: String, count: u32 },
}

#[derive(Serialize, JsonSchema)]
struct Variants {
    items: Vec<Variant>,
}

#[test]
fn tagged_variants_are_serialized_in_full() {
    let model = Variants {
        items: vec![
            Variant::Named {
                id: "A".into(),
                text: "Name".into(),
            },
            Variant::Count {
                id: "B".into(),
                count: 5,
            },
        ],
    };
    let schema = SchemaDocument::for_type::<Variants>().unwrap();
    let projection = FieldProjection::parse_root(&schema, "items", &[], &[]).unwrap();
    assert_eq!(
        serde_json::to_string(&projection.project(&model)).unwrap(),
        r#"{"items":[{"kind":"named","id":"A","text":"Name"},{"kind":"count","id":"B","count":5}]}"#
    );
}
