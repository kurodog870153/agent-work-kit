//! Typed inspection of generated standard JSON Schema.
//!
//! Models and Schemars own schema generation. These structs describe standard
//! keywords for inspection, not a second domain schema or a schema builder.
//! The original Schemars schema remains the complete serialization authority.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ContractError, ContractResult};

mod validation;

/// Domain-provided model with a generated public schema.
///
/// Implement this on domain models rather than making Core depend on a domain.
pub trait ContractSchema: JsonSchema {
    fn contract_schema() -> ContractResult<SchemaDocument> {
        SchemaDocument::for_type::<Self>()
    }

    fn input_schema() -> ContractResult<SchemaDocument> {
        SchemaDocument::for_input::<Self>()
    }
}

/// The actual contract identifier and value of one CLI payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypedData<T> {
    pub schema: String,
    pub value: T,
}

impl<T> TypedData<T> {
    pub fn new(schema: impl Into<String>, value: T) -> Self {
        Self {
            schema: schema.into(),
            value,
        }
    }
}

/// Shared success and failure wire format for the CLI boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TypedEnvelope<T, E> {
    Ok { data: TypedData<T> },
    Error { error: TypedData<E> },
}

impl<T: Serialize, E: Serialize + crate::model::PublicContract> TypedEnvelope<T, E> {
    /// Render a CLI response, returning whether the operation succeeded.
    pub fn render(&self, pretty: bool) -> (bool, String) {
        let encoded = if pretty {
            serde_json::to_string_pretty(self)
        } else {
            serde_json::to_string(self)
        };
        match encoded {
            Ok(text) => (matches!(self, Self::Ok { .. }), text),
            Err(_) => {
                let fallback = TypedEnvelope::<(), _>::Error {
                    error: TypedData::new(
                        E::ID,
                        ErrorFields {
                            reason: "serialize".to_owned(),
                            message: "Unable to serialize CLI output.".to_owned(),
                        },
                    ),
                };
                // This fallback consists entirely of strings and a fixed status tag.
                (
                    false,
                    serde_json::to_string(&fallback).expect("string-only error is serializable"),
                )
            }
        }
    }
}

impl<T: JsonSchema> ContractSchema for Vec<T> {}

/// Shared public error fields; domains compose these with their own details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorFields {
    /// Stable machine-readable failure reason.
    pub reason: String,
    /// Human-readable explanation of the failure.
    pub message: String,
}

/// Complete generated schema together with a typed keyword inspection view.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(with = "schemars::Schema")]
pub struct SchemaDocument {
    generated: schemars::Schema,
    #[serde(skip)]
    keywords: StandardSchema,
}

impl SchemaDocument {
    /// Derive the array response schema for arbitrary field projection and
    /// collection selection. Identity stays required; omitted data and empty
    /// selected collections are legal. Domain field definitions are not copied.
    pub fn for_projected_array<T: JsonSchema>(fixed: &[&str]) -> ContractResult<Self> {
        let original = Self::for_type::<Vec<T>>()?;
        let mut keywords = original.keywords.clone();
        let StandardSchema::Object(root) = &mut keywords else {
            return Err(ContractError::new(
                "invalid_schema",
                "Expected array response schema.",
            ));
        };
        root.description = Some(
            "Matching records with required identity and optional projected fields.".to_owned(),
        );
        let reference = match root.items.as_ref() {
            Some(StandardSchema::Object(items)) => items.reference.clone(),
            _ => None,
        };
        let item = if let Some(reference) = reference {
            let name = reference.strip_prefix("#/$defs/").ok_or_else(|| {
                ContractError::new(
                    "invalid_schema_reference",
                    "Expected a local item definition.",
                )
            })?;
            let name = name.replace("~1", "/").replace("~0", "~");
            root.definitions.get_mut(&name)
        } else {
            root.items.as_mut()
        };
        let Some(StandardSchema::Object(item)) = item else {
            return Err(ContractError::new(
                "invalid_schema",
                "Expected object response items.",
            ));
        };
        item.required.clear();
        for field in fixed {
            if !item.properties.contains_key(*field) {
                return Err(ContractError::new(
                    "invalid_schema",
                    "Fixed response field is not declared.",
                ));
            }
            item.required.insert((*field).to_owned());
        }
        let bytes = serde_json::to_vec(&keywords).map_err(schema_error)?;
        Self::from_generated(serde_json::from_slice(&bytes).map_err(schema_error)?)
    }

    pub fn for_type<T: JsonSchema + ?Sized>() -> ContractResult<Self> {
        let generated = schemars::generate::SchemaSettings::default()
            .for_serialize()
            .into_generator()
            .into_root_schema_for::<T>();
        Self::from_generated(generated)
    }

    pub fn for_input<T: JsonSchema + ?Sized>() -> ContractResult<Self> {
        Self::from_generated(
            schemars::generate::SchemaSettings::default()
                .for_deserialize()
                .into_generator()
                .into_root_schema_for::<T>(),
        )
    }

    pub fn from_generated(generated: schemars::Schema) -> ContractResult<Self> {
        // Inspect a known standard document through Serde, without borrowing
        // dynamically typed values from the Schemars accessors.
        let bytes = serde_json::to_vec(&generated).map_err(schema_error)?;
        let keywords = serde_json::from_slice(&bytes).map_err(schema_error)?;
        Ok(Self {
            generated,
            keywords,
        })
    }

    pub fn keywords(&self) -> &StandardSchema {
        &self.keywords
    }

    /// Discover stored field paths from generated properties and descriptions.
    /// Array item fields retain their parent path, without indices or wildcards.
    pub fn fields(&self) -> ContractResult<Vec<FieldInfo>> {
        let mut fields = BTreeMap::new();
        self.collect_fields(&self.keywords, "", &mut BTreeSet::new(), &mut fields, 0)?;
        Ok(fields.into_values().collect())
    }

    fn collect_fields(
        &self,
        schema: &StandardSchema,
        parent: &str,
        references: &mut BTreeSet<String>,
        fields: &mut BTreeMap<String, FieldInfo>,
        depth: usize,
    ) -> ContractResult<()> {
        if depth > 64 {
            return Err(ContractError::new(
                "schema_too_deep",
                "Schema nesting is too deep.",
            ));
        }
        let StandardSchema::Object(keywords) = schema else {
            return Ok(());
        };
        if let Some(reference) = &keywords.reference
            && references.insert(reference.clone())
        {
            let target = self.resolve_reference(reference)?;
            self.collect_fields(target, parent, references, fields, depth + 1)?;
            references.remove(reference);
        }
        for (name, property) in &keywords.properties {
            let path = if parent.is_empty() {
                name.clone()
            } else {
                format!("{parent}.{name}")
            };
            let description = match property {
                StandardSchema::Object(property) => {
                    property.description.clone().unwrap_or_default()
                }
                StandardSchema::Boolean(_) => String::new(),
            };
            let entry = fields.entry(path.clone()).or_insert_with(|| FieldInfo {
                name: path.clone(),
                description: String::new(),
            });
            if entry.description.is_empty() {
                entry.description = description;
            }
            self.collect_fields(property, &path, references, fields, depth + 1)?;
        }
        if let Some(items) = &keywords.items {
            self.collect_fields(items, parent, references, fields, depth + 1)?;
        }
        for branch in keywords
            .all_of
            .iter()
            .chain(&keywords.any_of)
            .chain(&keywords.one_of)
        {
            self.collect_fields(branch, parent, references, fields, depth + 1)?;
        }
        Ok(())
    }

    pub(crate) fn resolve_reference(&self, reference: &str) -> ContractResult<&StandardSchema> {
        if reference == "#" {
            return Ok(&self.keywords);
        }
        let name = reference.strip_prefix("#/$defs/").ok_or_else(|| {
            ContractError::new(
                "invalid_schema_reference",
                "Expected a local schema definition.",
            )
        })?;
        let name = name.replace("~1", "/").replace("~0", "~");
        let StandardSchema::Object(root) = &self.keywords else {
            return Err(ContractError::new(
                "invalid_schema_reference",
                "Boolean schema has no definitions.",
            ));
        };
        root.definitions.get(&name).ok_or_else(|| {
            ContractError::new(
                "missing_schema_definition",
                format!("Unknown schema definition: {name}"),
            )
        })
    }
}

impl PartialEq for SchemaDocument {
    fn eq(&self, other: &Self) -> bool {
        self.generated == other.generated
    }
}

impl<'de> Deserialize<'de> for SchemaDocument {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_generated(schemars::Schema::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

/// A fixed string keyword expressed using standard JSON Schema serialization.
/// Intended for model schema attributes that bind an existing schema ID or tag.
pub fn string_constant(value: &str) -> schemars::Schema {
    #[derive(Serialize)]
    struct Constant<'a> {
        #[serde(rename = "type")]
        instance_type: &'static str,
        #[serde(rename = "const")]
        value: &'a str,
    }
    let bytes = serde_json::to_vec(&Constant {
        instance_type: "string",
        value,
    })
    .expect("serializing a string schema is infallible");
    serde_json::from_slice(&bytes).expect("a string constant is a standard JSON Schema")
}

/// One field available for projection; description comes from model doc comments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldInfo {
    pub name: String,
    pub description: String,
}

fn schema_error(error: serde_json::Error) -> ContractError {
    ContractError::new("invalid_schema", error.to_string())
}

/// Standard boolean or object JSON Schema, with no custom discriminator.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StandardSchema {
    Boolean(bool),
    Object(Box<SchemaKeywords>),
}

/// JSON Schema's seven standard instance types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstanceType {
    Null,
    Boolean,
    Object,
    Array,
    Number,
    Integer,
    String,
}

/// The standard `type` keyword permits one type or a type array.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum InstanceTypes {
    One(InstanceType),
    Many(Vec<InstanceType>),
}

/// Scalar literals in generated enum and constant keywords.
///
/// Structured constants are deliberately not treated as arbitrary JSON data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScalarLiteral {
    String(String),
    Boolean(bool),
    Integer(i64),
    Unsigned(u64),
    Number(f64),
    Null,
}

/// Standard schema keywords used by discovery and structural queries.
///
/// Unknown keywords fail inspection rather than silently dropping constraints.
/// Named properties and definitions are maps of schemas, never maps of data.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SchemaKeywords {
    #[serde(rename = "$schema")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialect: Option<String>,
    #[serde(rename = "$id")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "$ref")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(rename = "$defs")]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub definitions: BTreeMap<String, StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A present null default is distinct from an absent default.
    #[serde(rename = "default", deserialize_with = "present_default")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_annotation: Option<crate::model::ContractValue>,
    #[serde(skip_serializing)]
    pub examples: Vec<serde::de::IgnoredAny>,
    #[serde(rename = "type")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_types: Option<InstanceTypes>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, StandardSchema>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub required: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_properties: Option<StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property_names: Option<StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_properties: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_properties: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<StandardSchema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prefix_items: Vec<StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_items: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unique_items: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contains: Option<StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_contains: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_contains: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub all_of: Vec<StandardSchema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<StandardSchema>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub one_of: Vec<StandardSchema>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not: Option<StandardSchema>,
    #[serde(rename = "if")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<StandardSchema>,
    #[serde(rename = "then")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consequence: Option<StandardSchema>,
    #[serde(rename = "else")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternative: Option<StandardSchema>,
    #[serde(rename = "const", deserialize_with = "present_literal")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constant: Option<ScalarLiteral>,
    #[serde(rename = "enum")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<ScalarLiteral>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclusive_minimum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclusive_maximum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple_of: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<bool>,
}

fn present_literal<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ScalarLiteral>, D::Error> {
    ScalarLiteral::deserialize(deserializer).map(Some)
}

pub(crate) fn present_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::model::ContractValue>, D::Error> {
    crate::model::ContractValue::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests;
