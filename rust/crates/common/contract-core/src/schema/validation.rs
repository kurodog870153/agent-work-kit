//! Structural checks over standard JSON Schema keywords, not business rules.

use std::collections::BTreeSet;

use super::{InstanceType, InstanceTypes, ScalarLiteral, SchemaDocument, StandardSchema};
use crate::model::ContractValue;
use crate::{ContractError, ContractResult};

impl SchemaDocument {
    pub fn validate_structure(&self) -> ContractResult<()> {
        self.check_node(self.keywords(), &mut BTreeSet::new(), 0)
    }

    fn check_node(
        &self,
        schema: &StandardSchema,
        seen: &mut BTreeSet<String>,
        depth: usize,
    ) -> ContractResult<()> {
        if depth > 128 {
            return Err(ContractError::new(
                "schema_too_deep",
                "Schema nesting is too deep.",
            ));
        }
        let StandardSchema::Object(node) = schema else {
            return Ok(());
        };
        if let Some(pattern) = &node.pattern {
            regex::Regex::new(pattern)
                .map_err(|_| ContractError::new("invalid_schema", "Invalid schema pattern."))?;
        }
        if let Some(reference) = &node.reference {
            let target = self.resolve_reference(reference)?;
            let mut aliases = BTreeSet::new();
            let mut alias = target;
            while let StandardSchema::Object(object) = alias {
                let Some(next) = &object.reference else {
                    break;
                };
                if !aliases.insert(next) {
                    return Err(ContractError::new(
                        "cyclic_schema_alias",
                        "Cyclic schema alias.",
                    ));
                }
                alias = self.resolve_reference(next)?;
            }
            if seen.insert(reference.clone()) {
                self.check_node(target, seen, depth + 1)?;
            }
        }
        for child in node
            .properties
            .values()
            .chain(node.definitions.values())
            .chain(node.all_of.iter())
            .chain(&node.any_of)
            .chain(&node.one_of)
            .chain(&node.prefix_items)
            .chain(node.items.iter())
            .chain(node.additional_properties.iter())
            .chain(node.property_names.iter())
            .chain(node.contains.iter())
            .chain(node.not.iter())
            .chain(node.condition.iter())
            .chain(node.consequence.iter())
            .chain(node.alternative.iter())
        {
            self.check_node(child, seen, depth + 1)?;
        }
        Ok(())
    }

    /// Validate declared example data against the generated wire schema.
    /// Formal parsing, domain invariants and operation authorization stay separate.
    pub fn matches(&self, value: &ContractValue) -> bool {
        self.matches_node(self.keywords(), value, 0)
    }

    pub(crate) fn matches_node(
        &self,
        schema: &StandardSchema,
        value: &ContractValue,
        depth: usize,
    ) -> bool {
        if depth > 128 {
            return false;
        }
        let StandardSchema::Object(node) = schema else {
            return matches!(schema, StandardSchema::Boolean(true));
        };
        let matches = |schema: &StandardSchema, value: &ContractValue| {
            self.matches_node(schema, value, depth + 1)
        };
        if node.reference.as_ref().is_some_and(|reference| {
            self.resolve_reference(reference)
                .map_or(true, |schema| !matches(schema, value))
        }) {
            return false;
        }
        if let Some(types) = &node.instance_types {
            let accepts = |ty: &InstanceType| match (ty, value) {
                (InstanceType::Null, ContractValue::Null)
                | (InstanceType::Boolean, ContractValue::Boolean(_))
                | (InstanceType::String, ContractValue::String(_))
                | (InstanceType::Object, ContractValue::Object(_))
                | (InstanceType::Array, ContractValue::Array(_))
                | (InstanceType::Integer, ContractValue::Integer(_) | ContractValue::Unsigned(_))
                | (
                    InstanceType::Number,
                    ContractValue::Integer(_)
                    | ContractValue::Unsigned(_)
                    | ContractValue::Number(_),
                ) => true,
                (InstanceType::Integer, ContractValue::Number(value)) => value.fract() == 0.0,
                _ => false,
            };
            if !match types {
                InstanceTypes::One(ty) => accepts(ty),
                InstanceTypes::Many(types) => types.iter().any(accepts),
            } {
                return false;
            }
        }
        if node
            .constant
            .as_ref()
            .is_some_and(|constant| !literal_matches(constant, value))
            || node
                .enum_values
                .as_ref()
                .is_some_and(|values| !values.iter().any(|literal| literal_matches(literal, value)))
            || !node.all_of.iter().all(|schema| matches(schema, value))
            || (!node.any_of.is_empty() && !node.any_of.iter().any(|schema| matches(schema, value)))
            || (!node.one_of.is_empty()
                && node
                    .one_of
                    .iter()
                    .filter(|schema| matches(schema, value))
                    .count()
                    != 1)
            || node
                .not
                .as_ref()
                .is_some_and(|schema| matches(schema, value))
        {
            return false;
        }
        if let Some(condition) = &node.condition {
            let branch = if matches(condition, value) {
                &node.consequence
            } else {
                &node.alternative
            };
            if branch
                .as_ref()
                .is_some_and(|schema| !matches(schema, value))
            {
                return false;
            }
        }
        match value {
            ContractValue::Object(values) => {
                if node
                    .min_properties
                    .is_some_and(|n| values.len() < n as usize)
                    || node
                        .max_properties
                        .is_some_and(|n| values.len() > n as usize)
                    || !node.required.iter().all(|key| values.contains_key(key))
                {
                    return false;
                }
                values.iter().all(|(key, value)| {
                    if node
                        .property_names
                        .as_ref()
                        .is_some_and(|schema| !matches(schema, &ContractValue::String(key.clone())))
                    {
                        return false;
                    }
                    node.properties.get(key).map_or_else(
                        || {
                            node.additional_properties
                                .as_ref()
                                .is_none_or(|schema| matches(schema, value))
                        },
                        |schema| matches(schema, value),
                    )
                })
            }
            ContractValue::Array(values) => {
                if node.min_items.is_some_and(|n| values.len() < n as usize)
                    || node.max_items.is_some_and(|n| values.len() > n as usize)
                    || (node.unique_items == Some(true)
                        && values
                            .iter()
                            .enumerate()
                            .any(|(i, value)| values[..i].contains(value)))
                {
                    return false;
                }
                if let Some(contains) = &node.contains {
                    let count = values
                        .iter()
                        .filter(|value| matches(contains, value))
                        .count();
                    if count < node.min_contains.unwrap_or(1) as usize
                        || node.max_contains.is_some_and(|n| count > n as usize)
                    {
                        return false;
                    }
                }
                values.iter().enumerate().all(|(index, value)| {
                    node.prefix_items
                        .get(index)
                        .or(node.items.as_ref())
                        .is_none_or(|schema| matches(schema, value))
                })
            }
            ContractValue::String(text) => {
                let length = text.chars().count();
                !node.min_length.is_some_and(|n| length < n as usize)
                    && !node.max_length.is_some_and(|n| length > n as usize)
                    && node.pattern.as_ref().is_none_or(|pattern| {
                        regex::Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(text))
                    })
            }
            ContractValue::Integer(number) => number_matches(node, *number as f64),
            ContractValue::Unsigned(number) => number_matches(node, *number as f64),
            ContractValue::Number(number) => number_matches(node, *number),
            _ => true,
        }
    }
}

fn literal_matches(literal: &ScalarLiteral, value: &ContractValue) -> bool {
    match (literal, value) {
        (ScalarLiteral::Null, ContractValue::Null) => true,
        (ScalarLiteral::String(a), ContractValue::String(b)) => a == b,
        (ScalarLiteral::Boolean(a), ContractValue::Boolean(b)) => a == b,
        (ScalarLiteral::Integer(a), ContractValue::Integer(b)) => a == b,
        (ScalarLiteral::Unsigned(a), ContractValue::Unsigned(b)) => a == b,
        (ScalarLiteral::Unsigned(a), ContractValue::Integer(b)) => u64::try_from(*b) == Ok(*a),
        (ScalarLiteral::Integer(a), ContractValue::Unsigned(b)) => u64::try_from(*a) == Ok(*b),
        (ScalarLiteral::Number(a), ContractValue::Number(b)) => a == b,
        (ScalarLiteral::Number(a), ContractValue::Integer(b)) => *a == *b as f64,
        (ScalarLiteral::Integer(a), ContractValue::Number(b)) => *a as f64 == *b,
        _ => false,
    }
}

fn number_matches(node: &super::SchemaKeywords, number: f64) -> bool {
    !node.minimum.is_some_and(|n| number < n)
        && !node.maximum.is_some_and(|n| number > n)
        && !node.exclusive_minimum.is_some_and(|n| number <= n)
        && !node.exclusive_maximum.is_some_and(|n| number >= n)
        && !node
            .multiple_of
            .is_some_and(|n| n <= 0.0 || (number / n).fract() != 0.0)
}
