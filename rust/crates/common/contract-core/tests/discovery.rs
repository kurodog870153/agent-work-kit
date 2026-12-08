use contract_core::discovery::{DescriptionKind, DiscoveryIndex, DiscoverySource, ValueType};
use contract_core::schema::SchemaDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// An item with an optional reference.
#[derive(Deserialize, Serialize, JsonSchema)]
struct Entry {
    /// Reference value present in serialized entries.
    reference: Option<String>,
}

/// Input containing entries.
#[derive(Deserialize, JsonSchema)]
struct Input {
    /// Entries to process.
    entries: Vec<Entry>,
}

/// Output containing entries.
#[derive(Serialize, JsonSchema)]
struct Output {
    /// Entries processed by the operation.
    entries: Vec<Entry>,
}

#[test]
fn discovery_queries_rebuild_from_effective_wire_types() {
    let build = || {
        DiscoveryIndex::build(vec![
            DiscoverySource::new(
                "input",
                DescriptionKind::Request,
                SchemaDocument::for_input::<Input>().unwrap(),
            ),
            DiscoverySource::new(
                "output",
                DescriptionKind::Response,
                SchemaDocument::for_type::<Output>().unwrap(),
            ),
        ])
        .unwrap()
    };

    let input: Input = serde_json::from_str(r#"{"entries":[{}]}"#).unwrap();
    let output = Output {
        entries: input.entries,
    };
    assert_eq!(
        serde_json::to_string(&output).unwrap(),
        r#"{"entries":[{"reference":null}]}"#
    );

    let first = build();
    let fresh = build();
    let mut ids = Vec::new();
    for (contract, required) in [("input", false), ("output", true)] {
        let root = first.contract(contract).unwrap();
        assert_eq!(root.shape.value_type, ValueType::Object);
        assert!(root.shape.object_id.is_none());
        let array = &root.fields.as_ref().unwrap()[0].shape;
        let item = array.items.as_ref().unwrap();
        let id = item.shape.object_id.as_deref().unwrap();
        let entry = fresh.object(id).unwrap();
        assert_eq!(entry.fields[0].required, required);
        assert!(entry.fields[0].shape.nullable);
        ids.push(id);
    }
    assert_ne!(ids[0], ids[1]);
}
