//! Scaffold derivation from generated standard JSON Schema.
use crate::model::{ContractRecord, ContractValue};
use crate::schema::{InstanceType, InstanceTypes, ScalarLiteral, SchemaDocument, StandardSchema};
use crate::{ContractError, ContractResult};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Scaffold {
    pub value: ContractValue,
    pub unresolved_paths: Vec<String>,
    pub selected_branches: BTreeMap<String, String>,
}

pub fn derive(
    record: &ContractRecord,
    branches: BTreeMap<String, String>,
) -> ContractResult<Scaffold> {
    let mut builder = Builder {
        document: &record.schema,
        branches: &branches,
        unresolved: BTreeSet::new(),
        used: BTreeSet::new(),
    };
    let value = builder.node(record.schema.keywords(), "", 0)?;
    if branches.keys().any(|path| !builder.used.contains(path)) {
        return Err(ContractError::new(
            "invalid_branch",
            "Branch is unknown or its parent was not selected.",
        ));
    }
    Ok(Scaffold {
        value,
        unresolved_paths: builder.unresolved.into_iter().collect(),
        selected_branches: branches,
    })
}

struct Builder<'a> {
    document: &'a SchemaDocument,
    branches: &'a BTreeMap<String, String>,
    unresolved: BTreeSet<String>,
    used: BTreeSet<String>,
}

fn literal(value: &ScalarLiteral) -> ContractValue {
    match value {
        ScalarLiteral::Null => ContractValue::Null,
        ScalarLiteral::Boolean(value) => ContractValue::Boolean(*value),
        ScalarLiteral::Integer(value) => ContractValue::Integer(*value),
        ScalarLiteral::Number(value) => ContractValue::Number(*value),
        ScalarLiteral::String(value) => ContractValue::String(value.clone()),
    }
}

impl Builder<'_> {
    fn unresolved(&mut self, pointer: &str) -> ContractValue {
        self.unresolved.insert(pointer.to_owned());
        ContractValue::Null
    }

    fn variant_matches(&self, schema: &StandardSchema, variant: &str, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        let StandardSchema::Object(node) = schema else {
            return false;
        };
        if let Some(reference) = &node.reference {
            return self
                .document
                .resolve_reference(reference)
                .is_ok_and(|schema| self.variant_matches(schema, variant, depth + 1));
        }
        if let Some(ScalarLiteral::String(value)) = &node.constant {
            return value == variant;
        }
        if let Some(values) = &node.enum_values {
            return values
                .iter()
                .any(|value| matches!(value, ScalarLiteral::String(value) if value == variant));
        }
        node.properties
            .values()
            .any(|schema| self.variant_matches(schema, variant, depth + 1))
    }

    fn node(
        &mut self,
        schema: &StandardSchema,
        pointer: &str,
        depth: usize,
    ) -> ContractResult<ContractValue> {
        if depth > 64 {
            return Err(ContractError::new(
                "schema_too_deep",
                "Schema nesting is too deep.",
            ));
        }
        let StandardSchema::Object(node) = schema else {
            return Ok(self.unresolved(pointer));
        };
        if let Some(reference) = &node.reference {
            return self.node(
                self.document.resolve_reference(reference)?,
                pointer,
                depth + 1,
            );
        }
        if let Some(constant) = &node.constant {
            return Ok(literal(constant));
        }
        if let Some(values) = &node.enum_values {
            if let Some(variant) = self.branches.get(pointer) {
                let value = values
                    .iter()
                    .find(|value| matches!(value, ScalarLiteral::String(value) if value == variant))
                    .ok_or_else(|| {
                        ContractError::new("unknown_variant", "Unknown enum variant.")
                    })?;
                self.used.insert(pointer.to_owned());
                return Ok(literal(value));
            }
            return Ok(if values.len() == 1 {
                literal(&values[0])
            } else {
                self.unresolved(pointer)
            });
        }
        let alternatives = if !node.one_of.is_empty() {
            &node.one_of
        } else {
            &node.any_of
        };
        if !alternatives.is_empty() {
            if let Some(variant) = self.branches.get(pointer) {
                let branch = alternatives
                    .iter()
                    .find(|schema| self.variant_matches(schema, variant, 0))
                    .ok_or_else(|| {
                        ContractError::new("unknown_variant", "Unknown schema variant.")
                    })?;
                self.used.insert(pointer.to_owned());
                return self.node(branch, pointer, depth + 1);
            }
            let branches: Vec<_> = alternatives.iter().filter(|schema| {
                !matches!(schema, StandardSchema::Object(node) if matches!(node.instance_types, Some(InstanceTypes::One(InstanceType::Null))))
            }).collect();
            return if branches.len() == 1 {
                self.node(branches[0], pointer, depth + 1)
            } else {
                Ok(self.unresolved(pointer))
            };
        }
        if !node.all_of.is_empty() {
            let mut merged = BTreeMap::new();
            for branch in &node.all_of {
                match self.node(branch, pointer, depth + 1)? {
                    ContractValue::Object(values) => merged.extend(values),
                    other => return Ok(other),
                }
            }
            if node.properties.is_empty() {
                return Ok(ContractValue::Object(merged));
            }
        }
        if !node.properties.is_empty()
            || matches!(
                node.instance_types,
                Some(InstanceTypes::One(InstanceType::Object))
            )
        {
            let mut object = BTreeMap::new();
            for (name, child) in &node.properties {
                let path = format!("{pointer}/{}", encode_segment(name));
                if node.required.contains(name)
                    || self
                        .branches
                        .keys()
                        .any(|branch| branch == &path || branch.starts_with(&format!("{path}/")))
                {
                    object.insert(name.clone(), self.node(child, &path, depth + 1)?);
                }
            }
            return Ok(ContractValue::Object(object));
        }
        if let Some(items) = &node.items {
            let prefix = format!("{pointer}/");
            let mut indices = BTreeSet::new();
            for suffix in self
                .branches
                .keys()
                .filter_map(|path| path.strip_prefix(&prefix))
            {
                let index = suffix
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .parse::<usize>()
                    .map_err(|_| {
                        ContractError::new("invalid_branch", "Expected array branch index.")
                    })?;
                indices.insert(index);
            }
            if indices.iter().copied().ne(0..indices.len()) {
                return Err(ContractError::new(
                    "invalid_branch",
                    "Array branch indices must start at zero without gaps.",
                ));
            }
            if indices.is_empty() && node.min_items.unwrap_or_default() > 0 {
                return Ok(self.unresolved(pointer));
            }
            let mut values = Vec::new();
            for index in indices {
                values.push(self.node(items, &format!("{pointer}/{index}"), depth + 1)?);
            }
            if values.len() < node.min_items.unwrap_or_default() as usize {
                self.unresolved.insert(pointer.to_owned());
            }
            return Ok(ContractValue::Array(values));
        }
        Ok(self.unresolved(pointer))
    }
}

/// Encode a segment as an RFC 6901 JSON pointer token.
pub fn encode_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// Decode a field pointer into its tokens.
pub fn decode_pointer(pointer: &str) -> ContractResult<Vec<String>> {
    if !pointer.starts_with('/') || pointer.len() == 1 {
        return Err(ContractError::new(
            "invalid_pointer",
            "A field pointer must start with / and name a field.",
        ));
    }
    pointer[1..]
        .split('/')
        .map(|segment| {
            let mut decoded = String::new();
            let mut chars = segment.chars();
            while let Some(character) = chars.next() {
                if character == '~' {
                    match chars.next() {
                        Some('0') => decoded.push('~'),
                        Some('1') => decoded.push('/'),
                        _ => {
                            return Err(ContractError::new(
                                "invalid_pointer",
                                "Invalid RFC 6901 escape.",
                            ));
                        }
                    }
                } else {
                    decoded.push(character);
                }
            }
            Ok(decoded)
        })
        .collect()
}

#[cfg(test)]
mod tests;
