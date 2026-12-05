use super::*;
use crate::schema::SchemaDocument;
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
struct Conclusion {
    criterion_id: String,
    verdict: String,
}

#[derive(Serialize, JsonSchema)]
struct Record {
    conclusions: Vec<Conclusion>,
    items: Vec<Conclusion>,
}

fn projection(fields: &str) -> FieldProjection {
    FieldProjection::parse(
        &SchemaDocument::for_type::<Record>().unwrap(),
        fields,
        &[],
        &[],
    )
    .unwrap()
}

const RULES: &[CollectionRule<'_>] = &[
    CollectionRule {
        path: "conclusions",
        identity: "criterion_id",
        ordered: true,
    },
    CollectionRule {
        path: "items",
        identity: "criterion_id",
        ordered: false,
    },
];

fn selectors(args: &[&str], fields: &str) -> ContractResult<BTreeMap<String, CollectionSelection>> {
    parse(
        &args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
        RULES,
        &projection(fields),
    )
}

#[test]
fn ids_then_last_is_independent_of_argument_order_and_keeps_stored_order() {
    let records = [
        Conclusion {
            criterion_id: "A01".into(),
            verdict: "failed".into(),
        },
        Conclusion {
            criterion_id: "A02".into(),
            verdict: "passed".into(),
        },
        Conclusion {
            criterion_id: "A01".into(),
            verdict: "passed".into(),
        },
    ];
    for args in [
        ["conclusions.criterion_id=A01", "conclusions=last"],
        ["conclusions=last", "conclusions.criterion_id=A01"],
    ] {
        let selected = selectors(&args, "conclusions.verdict").unwrap();
        let values = selected["conclusions"].select(&records, |item| Some(&item.criterion_id));
        assert_eq!(values.len(), 1);
        assert!(std::ptr::eq(values[0], &records[2]));
    }
    let selected = selectors(&["conclusions.criterion_id=A02,A01"], "conclusions").unwrap();
    assert_eq!(
        selected["conclusions"]
            .select(&records, |item| Some(&item.criterion_id))
            .len(),
        3
    );
}

#[test]
fn empty_and_missing_matches_stay_empty_and_collections_are_independent() {
    let selected = selectors(
        &[
            "conclusions.criterion_id=missing",
            "conclusions=last",
            "items.criterion_id=last,all",
        ],
        "all",
    )
    .unwrap();
    assert!(
        selected["conclusions"]
            .select::<Conclusion>(&[], |item| Some(&item.criterion_id))
            .is_empty()
    );
    let records = [Conclusion {
        criterion_id: "last".into(),
        verdict: "passed".into(),
    }];
    assert!(
        selected["conclusions"]
            .select(&records, |item| Some(&item.criterion_id))
            .is_empty()
    );
    assert_eq!(
        selected["items"]
            .select(&records, |item| Some(&item.criterion_id))
            .len(),
        1
    );
}

#[test]
fn rejects_duplicate_undeclared_unordered_and_unused_selectors() {
    for args in [
        vec!["conclusions=last", "conclusions=last"],
        vec![
            "conclusions.criterion_id=A01",
            "conclusions.criterion_id=A02",
        ],
        vec!["conclusions.criterion_id=A01,A01"],
        vec!["conclusions.criterion_id=A01,"],
        vec!["conclusions.id=A01"],
        vec!["conclusions.verdict=passed"],
        vec!["conclusions=first"],
        vec!["items=last"],
        vec!["conclusions[0]=last"],
        vec!["unknown=last"],
        vec!["conclusions.criterion_id=A01=B01"],
    ] {
        assert!(selectors(&args, "all").is_err(), "accepted {args:?}");
    }
    assert!(selectors(&["conclusions=last"], "items").is_err());
}
