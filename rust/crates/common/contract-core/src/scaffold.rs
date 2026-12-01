//! Structural scaffold derivation from a contract's declared schema.
//!
//! Scaffolds describe shape only. They never stand in for business validation,
//! evidence or approval.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{ContractError, ContractResult};
use crate::model::{ContractRecord, ContractValue, SchemaNode};

/// Result of deriving a scaffold: value, unresolved pointers and used branches.
#[derive(Debug, Clone, PartialEq)]
pub struct Scaffold {
    pub value: ContractValue,
    pub unresolved_paths: Vec<String>,
    pub selected_branches: BTreeMap<String, String>,
}

#[derive(Default)]
struct Builder {
    unresolved: BTreeSet<String>,
    used: BTreeSet<String>,
}

/// Derive the scaffold of a caller-constructible request contract.
pub fn derive(
    record: &ContractRecord,
    branches: BTreeMap<String, String>,
) -> ContractResult<Scaffold> {
    let mut builder = Builder::default();
    let mut object = BTreeMap::new();
    for field in &record.description.fields {
        let pointer = format!("/{}", encode_segment(&field.name));
        if !field.required
            && !branches
                .keys()
                .any(|path| path == &pointer || path.starts_with(&format!("{pointer}/")))
        {
            continue;
        }
        let value = if let Some(constant) = &field.constant {
            constant.clone()
        } else if let Some(schema) = &field.schema {
            builder.node(schema, record, &pointer, &branches, 0)?
        } else if field.field_type == crate::model::FieldType::Array {
            ContractValue::Array(Vec::new())
        } else {
            builder.unresolved.insert(pointer.clone());
            ContractValue::Null
        };
        object.insert(field.name.clone(), value);
    }
    for pointer in branches.keys() {
        if !builder.used.contains(pointer) {
            return Err(ContractError::new(
                "invalid_branch",
                "Branch is unknown or its parent was not selected.",
            ));
        }
    }
    Ok(Scaffold {
        value: ContractValue::Object(object),
        unresolved_paths: builder.unresolved.into_iter().collect(),
        selected_branches: branches,
    })
}

impl Builder {
    fn node(
        &mut self,
        schema: &SchemaNode,
        record: &ContractRecord,
        pointer: &str,
        branches: &BTreeMap<String, String>,
        depth: usize,
    ) -> ContractResult<ContractValue> {
        if depth > 32 {
            return Err(ContractError::new(
                "schema_too_deep",
                "Schema nesting is too deep.",
            ));
        }
        match schema {
            SchemaNode::Reference { reference } => {
                let target = record.definitions.get(reference).ok_or_else(|| {
                    ContractError::new(
                        "missing_schema_definition",
                        format!("Unknown definition: {reference}"),
                    )
                })?;
                self.node(target, record, pointer, branches, depth + 1)
            }
            SchemaNode::Constant { value } => Ok(value.clone()),
            SchemaNode::Nullable { schema } | SchemaNode::Described { schema, .. } => {
                self.node(schema, record, pointer, branches, depth + 1)
            }
            SchemaNode::Scalar { .. } | SchemaNode::Map { .. } | SchemaNode::Open => {
                self.unresolved.insert(pointer.to_owned());
                Ok(ContractValue::Null)
            }
            SchemaNode::Array { items, min_items } => {
                let prefix = format!("{pointer}/");
                let mut indices = BTreeSet::new();
                for path in branches
                    .keys()
                    .filter_map(|path| path.strip_prefix(&prefix))
                {
                    let index = path.split('/').next().unwrap_or_default();
                    let index = index.parse::<usize>().map_err(|_| {
                        ContractError::new(
                            "invalid_branch",
                            format!("Expected array index at {pointer}"),
                        )
                    })?;
                    indices.insert(index);
                }
                if indices.iter().copied().ne(0..indices.len()) {
                    return Err(ContractError::new(
                        "invalid_branch",
                        format!("Array branch indices must start at zero without gaps: {pointer}"),
                    ));
                }
                if indices.is_empty() && *min_items > 0 {
                    self.unresolved.insert(pointer.to_owned());
                    return Ok(ContractValue::Null);
                }
                let mut values = Vec::new();
                for index in indices {
                    values.push(self.node(
                        items,
                        record,
                        &format!("{pointer}/{index}"),
                        branches,
                        depth + 1,
                    )?);
                }
                if (values.len() as u64) < *min_items {
                    self.unresolved.insert(pointer.to_owned());
                }
                Ok(ContractValue::Array(values))
            }
            SchemaNode::Branch { alternatives } => {
                if let Some(variant) = branches.get(pointer) {
                    let selected = alternatives.iter().find(|node| match node {
                        SchemaNode::Constant { value } => value.as_str() == Some(variant.as_str()),
                        SchemaNode::Object { properties, .. } => properties.values().any(|node| {
                            matches!(node, SchemaNode::Constant { value } if value.as_str() == Some(variant.as_str()))
                        }),
                        _ => false,
                    }).ok_or_else(|| ContractError::new(
                        "unknown_variant",
                        format!("Unknown variant at {pointer}"),
                    ))?;
                    self.used.insert(pointer.to_owned());
                    self.node(selected, record, pointer, branches, depth + 1)
                } else {
                    self.unresolved.insert(pointer.to_owned());
                    Ok(ContractValue::Null)
                }
            }
            SchemaNode::Object {
                required,
                properties,
                discriminator,
            } => {
                if let Some(discriminator) = discriminator {
                    let variant = branches.get(pointer).ok_or_else(|| {
                        ContractError::new(
                            "missing_branch",
                            format!("Branch must be selected: {pointer}"),
                        )
                    })?;
                    let reference = discriminator.mapping.get(variant).ok_or_else(|| {
                        ContractError::new(
                            "unknown_variant",
                            format!("Unknown variant at {pointer}"),
                        )
                    })?;
                    self.used.insert(pointer.to_owned());
                    let target = record.definitions.get(reference).ok_or_else(|| {
                        ContractError::new(
                            "missing_schema_definition",
                            format!("Unknown definition: {reference}"),
                        )
                    })?;
                    return self.node(target, record, pointer, branches, depth + 1);
                }
                let mut object = BTreeMap::new();
                for (name, child) in properties {
                    let path = format!("{pointer}/{}", encode_segment(name));
                    if !required.contains(name)
                        && !branches.keys().any(|branch| {
                            branch == &path || branch.starts_with(&format!("{path}/"))
                        })
                    {
                        continue;
                    }
                    object.insert(
                        name.clone(),
                        self.node(child, record, &path, branches, depth + 1)?,
                    );
                }
                Ok(ContractValue::Object(object))
            }
        }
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
