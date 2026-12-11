//! Compact discovery descriptions derived from the effective wire schemas.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::ContractValue;
use crate::schema::{
    InstanceType, InstanceTypes, ScalarLiteral, SchemaDocument, SchemaKeywords, StandardSchema,
};
use crate::{ContractError, ContractResult};

/// The role of a data contract in the public CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DescriptionKind {
    Request,
    Response,
    Artifact,
}

/// Value types exposed by discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    String,
    Number,
    Boolean,
    Object,
    Array,
    Null,
    Json,
}

/// Type information shared across roots, fields and array items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ValueShape {
    /// JSON type of the non-null value, or null for a null-only value.
    #[serde(rename = "type")]
    pub value_type: ValueType,
    /// Whether this value accepts JSON null.
    pub nullable: bool,
    /// Semantic format of the value, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Allowed non-null values.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "choices_schema")]
    pub choices: Option<Vec<ScalarLiteral>>,
    /// Object definition to query using describe --object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_id: Option<String>,
    /// Shape of each array element.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<ItemDescription>>,
}

/// A value in a homogeneous array.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemDescription {
    /// Model documentation and applicable value restrictions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(flatten)]
    pub shape: ValueShape,
}

/// A first-level property of the described object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FieldDescription {
    /// Property name in JSON.
    pub name: String,
    /// Model documentation and applicable value restrictions.
    pub description: String,
    /// Whether the property must be present.
    pub required: bool,
    #[serde(flatten)]
    pub shape: ValueShape,
    /// Declared default, including explicit null.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::schema::present_default"
    )]
    #[schemars(schema_with = "metadata_schema")]
    pub default: Option<ContractValue>,
}

/// An interaction or restriction on properties of an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Constraint {
    /// Properties involved in this restriction.
    pub fields: Vec<String>,
    /// Conditions and resulting requirements.
    pub description: String,
}

/// Public description of one data contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ContractDescription {
    /// Contract identifier accepted by describe --contract.
    pub contract_id: String,
    /// Purpose and applicable restrictions of the contract root.
    pub description: String,
    /// Public role of the contract.
    pub kind: DescriptionKind,
    #[serde(flatten)]
    pub shape: ValueShape,
    /// First-level properties when the root is an object.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<FieldDescription>>,
    /// Restrictions on the root object and its properties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
}

/// Public description of one reusable nested object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ObjectDescription {
    /// Object identifier accepted by describe --object.
    pub object_id: String,
    /// Purpose and applicable restrictions of the object.
    pub description: String,
    /// First-level properties of this object.
    pub fields: Vec<FieldDescription>,
    /// Restrictions on the object and its properties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
}

impl crate::schema::ContractSchema for ContractDescription {}
impl crate::schema::ContractSchema for ObjectDescription {}

impl crate::model::PublicContract for ContractDescription {
    const ID: &'static str = crate::payload::CONTRACT_DESCRIPTION_RESPONSE;
    const KIND: crate::model::ContractKind = crate::model::ContractKind::Response;
}

impl crate::model::PublicContract for ObjectDescription {
    const ID: &'static str = crate::payload::OBJECT_DESCRIPTION_RESPONSE;
    const KIND: crate::model::ContractKind = crate::model::ContractKind::Response;
}

const METADATA_FORMAT: &str = "contract-metadata-value";
const CHOICE_FORMAT: &str = "contract-metadata-choice";

fn metadata_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    metadata_value_schema(METADATA_FORMAT)
}

fn metadata_value_schema(format: &'static str) -> schemars::Schema {
    #[derive(Serialize)]
    struct MetadataSchema {
        format: &'static str,
    }
    let bytes = serde_json::to_vec(&MetadataSchema { format })
        .expect("metadata annotation is serializable");
    serde_json::from_slice(&bytes).expect("metadata annotation is a schema")
}

fn choices_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    #[derive(Serialize)]
    struct ArraySchema {
        #[serde(rename = "type")]
        instance_type: &'static str,
        items: schemars::Schema,
    }
    let bytes = serde_json::to_vec(&ArraySchema {
        instance_type: "array",
        items: metadata_value_schema(CHOICE_FORMAT),
    })
    .expect("choices annotation is serializable");
    serde_json::from_slice(&bytes).expect("choices annotation is a schema")
}

/// A named effective schema supplied by a contract owner.
pub struct DiscoverySource {
    id: String,
    kind: DescriptionKind,
    schema: SchemaDocument,
    description: Option<String>,
    metadata: bool,
}

impl DiscoverySource {
    pub fn new(id: impl Into<String>, kind: DescriptionKind, schema: SchemaDocument) -> Self {
        Self {
            id: id.into(),
            kind,
            schema,
            description: None,
            metadata: false,
        }
    }

    /// Supply the contract purpose when the root type has no model documentation.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Supply the two payloads whose fields describe discovery metadata.
    pub fn description_responses(contract_id: &str, object_id: &str) -> ContractResult<[Self; 2]> {
        Ok([
            Self {
                metadata: true,
                ..Self::new(
                    contract_id,
                    DescriptionKind::Response,
                    SchemaDocument::for_type::<ContractDescription>()?,
                )
            },
            Self {
                metadata: true,
                ..Self::new(
                    object_id,
                    DescriptionKind::Response,
                    SchemaDocument::for_type::<ObjectDescription>()?,
                )
            },
        ])
    }
}

/// An index rebuilt from effective schemas for each independent discovery invocation.
pub struct DiscoveryIndex {
    contracts: BTreeMap<String, ContractDescription>,
    objects: BTreeMap<String, ObjectDescription>,
}

impl DiscoveryIndex {
    pub fn build(mut sources: Vec<DiscoverySource>) -> ContractResult<Self> {
        sources.sort_by(|a, b| a.id.cmp(&b.id));
        let kinds: BTreeMap<_, _> = sources.iter().map(|s| (s.id.as_str(), s.kind)).collect();
        if kinds.len() != sources.len() || kinds.keys().any(|id| id.trim().is_empty()) {
            return Err(invalid("Contract IDs must be nonempty and unique."));
        }
        let mut index = Self {
            contracts: BTreeMap::new(),
            objects: BTreeMap::new(),
        };
        let mut identities = BTreeMap::new();
        for source in &sources {
            source.schema.validate_structure()?;
            let mut builder = Builder {
                source,
                kinds: &kinds,
                objects: &mut index.objects,
                identities: &mut identities,
            };
            let description = builder
                .root()
                .map_err(|error| invalid(format!("{}: {}", source.id, error.message())))?;
            index.contracts.insert(source.id.clone(), description);
        }
        Ok(index)
    }

    pub fn contract(&self, id: &str) -> ContractResult<&ContractDescription> {
        self.contracts
            .get(id)
            .ok_or_else(|| ContractError::new("unknown_contract_id", "Unknown contract ID."))
    }

    pub fn object(&self, id: &str) -> ContractResult<&ObjectDescription> {
        self.objects
            .get(id)
            .ok_or_else(|| ContractError::new("unknown_object_id", "Unknown object ID."))
    }
}

type ObjectIdentity = BTreeMap<String, Vec<u8>>;

struct Builder<'a> {
    source: &'a DiscoverySource,
    kinds: &'a BTreeMap<&'a str, DescriptionKind>,
    objects: &'a mut BTreeMap<String, ObjectDescription>,
    identities: &'a mut BTreeMap<String, (String, ObjectIdentity)>,
}

struct Effective<'a> {
    node: &'a SchemaKeywords,
    name: Option<String>,
    nullable: bool,
    description: Option<&'a str>,
    default: Option<&'a ContractValue>,
}

struct Location<'a> {
    parent: &'a str,
    name: &'a str,
}

impl Builder<'_> {
    fn root(&mut self) -> ContractResult<ContractDescription> {
        let schema = self.source.schema.keywords();
        let mut effective = effective_schema(&self.source.schema, schema)?;
        effective.description = effective.description.or(self.source.description.as_deref());
        let namespace = effective
            .name
            .as_deref()
            .or(effective.node.title.as_deref())
            .unwrap_or(&self.source.id);
        let location = Location {
            parent: &self.source.id,
            name: namespace,
        };
        let (shape, description) = self.shape(&effective, &location, true, 0)?;
        let (fields, constraints) = if shape.value_type == ValueType::Object {
            let (fields, constraints) = self.fields(effective.node, namespace)?;
            (Some(fields), constraints)
        } else {
            (None, Vec::new())
        };
        Ok(ContractDescription {
            contract_id: self.source.id.clone(),
            description: required_description(description, &self.source.id)?,
            kind: self.source.kind,
            shape,
            fields,
            constraints,
        })
    }

    fn shape(
        &mut self,
        effective: &Effective<'_>,
        location: &Location<'_>,
        root: bool,
        array_depth: usize,
    ) -> ContractResult<(ValueShape, Option<String>)> {
        if array_depth >= 128 {
            return Err(invalid("Array item nesting exceeds the discovery limit."));
        }
        let node = effective.node;
        let alternatives = alternatives(node)?;
        check_supported(node)?;
        let mut literals = literals(node)?;
        let mut alternatives = alternatives;
        if literals.is_none() && !alternatives.is_empty() {
            // Schemars describes documented unit variants as scalar alternatives.
            let scalar_choices = alternatives
                .iter()
                .map(|variant| {
                    let variant = keywords(variant).ok()?;
                    let values = literals_for_alternative(variant)?;
                    let allowed = SchemaKeywords {
                        constant: variant.constant.clone(),
                        enum_values: variant.enum_values.clone(),
                        instance_types: variant.instance_types.clone(),
                        description: variant.description.clone(),
                        ..Default::default()
                    };
                    (encode(variant).ok()? == encode(&allowed).ok()?).then_some(values)
                })
                .collect::<Option<Vec<_>>>();
            if let Some(choices) = scalar_choices {
                literals = Some(choices.into_iter().flatten().collect());
                alternatives = &[];
            }
        }
        let (mut value_type, mut nullable, mut format) = if matches!(
            node.format.as_deref(),
            Some(METADATA_FORMAT | CHOICE_FORMAT)
        ) {
            if !self.source.metadata || node.instance_types.is_some() {
                return Err(invalid(
                    "JSON metadata values are limited to discovery descriptions.",
                ));
            }
            (
                ValueType::Json,
                node.format.as_deref() == Some(METADATA_FORMAT),
                None,
            )
        } else {
            value_type(node, literals.as_deref(), alternatives)?
        };
        if let Some(choices) = &literals {
            nullable &= choices.contains(&ScalarLiteral::Null);
            if nullable && choices.iter().all(|value| *value == ScalarLiteral::Null) {
                value_type = ValueType::Null;
                format = None;
            }
        }
        if value_type != ValueType::Json {
            nullable = effective.nullable;
        }
        if value_type == ValueType::Null && !nullable {
            return Err(invalid("A null-only schema must permit null."));
        }
        let choices = literals
            .map(|values| {
                values
                    .into_iter()
                    .filter(|value| *value != ScalarLiteral::Null)
                    .collect::<Vec<_>>()
            })
            .filter(|values| !values.is_empty());
        let mut shape = ValueShape {
            value_type,
            nullable,
            format,
            choices,
            object_id: None,
            items: None,
        };
        let mut description = effective.description.map(str::to_owned).unwrap_or_default();
        append_restrictions(node, &mut description);
        match value_type {
            ValueType::Object if !root => {
                if let Some(ids) = self.schema_dispatch(alternatives)? {
                    append(
                        &mut description,
                        &format!(
                            "Read schema and use describe --contract with one of: {}.",
                            ids.join(", ")
                        ),
                    );
                } else {
                    shape.object_id = Some(self.index_object(effective, location)?);
                }
            }
            ValueType::Array => {
                let item = node
                    .items
                    .as_ref()
                    .ok_or_else(|| invalid("Array schema must define homogeneous items."))?;
                let item = effective_schema(&self.source.schema, item)?;
                let item_name = format!("{}_item", location.name);
                let (shape_value, description) = self.shape(
                    &item,
                    &Location {
                        parent: location.parent,
                        name: &item_name,
                    },
                    false,
                    array_depth + 1,
                )?;
                shape.items = Some(Box::new(ItemDescription {
                    shape: shape_value,
                    description,
                }));
            }
            _ => {}
        }
        Ok((
            shape,
            (!description.trim().is_empty()).then_some(description),
        ))
    }

    fn index_object(
        &mut self,
        effective: &Effective<'_>,
        location: &Location<'_>,
    ) -> ContractResult<String> {
        let node = effective.node;
        let name = effective
            .name
            .as_deref()
            .or(node.title.as_deref())
            .unwrap_or(location.name);
        let identity = object_identity(&self.source.schema, node, self.source.metadata)?;
        if let Some((id, _)) = self
            .identities
            .iter()
            .find(|(_, (candidate, existing))| candidate == name && existing == &identity)
        {
            return Ok(id.clone());
        }
        let mut candidates = [
            name.to_owned(),
            format!("{}.{name}", location.parent),
            format!("{}.{name}", self.source.id),
        ]
        .into_iter()
        .chain((2..).map(|n| format!("{}.{name}.{n}", self.source.id)));
        let id = candidates
            .find(|id| !self.identities.contains_key(id))
            .unwrap();
        // Reserve the ID before descending through fields so recursive references terminate.
        self.identities
            .insert(id.clone(), (name.to_owned(), identity));
        let (fields, constraints) = self.fields(node, name)?;
        let mut description = node.description.clone().unwrap_or_default();
        append_restrictions(node, &mut description);
        self.objects.insert(
            id.clone(),
            ObjectDescription {
                object_id: id.clone(),
                description: required_description(Some(description), &id)?,
                fields,
                constraints,
            },
        );
        Ok(id)
    }

    fn fields(
        &mut self,
        node: &SchemaKeywords,
        parent: &str,
    ) -> ContractResult<(Vec<FieldDescription>, Vec<Constraint>)> {
        let variants = alternatives(node)?;
        if variants.is_empty() {
            let fields = node
                .properties
                .iter()
                .map(|(name, schema)| {
                    self.field(parent, name, schema, node.required.contains(name))
                })
                .collect::<ContractResult<_>>()?;
            return Ok((fields, Vec::new()));
        }
        if !node.properties.is_empty()
            || !node.required.is_empty()
            || node.additional_properties.is_some()
        {
            return Err(invalid(
                "Tagged alternatives with outer object properties or restrictions are unsupported.",
            ));
        }
        self.tagged_fields(parent, variants)
    }

    fn field(
        &mut self,
        parent: &str,
        name: &str,
        schema: &StandardSchema,
        required: bool,
    ) -> ContractResult<FieldDescription> {
        let effective = effective_schema(&self.source.schema, schema)?;
        let (shape, description) = self.shape(&effective, &Location { parent, name }, false, 0)?;
        if effective
            .default
            .is_some_and(|value| !self.source.schema.matches_node(schema, value, 0))
        {
            return Err(invalid(format!(
                "Default contradicts the value schema: {parent}.{name}"
            )));
        }
        Ok(FieldDescription {
            name: name.to_owned(),
            description: required_description(description, &format!("{parent}.{name}"))?,
            required,
            shape,
            default: effective.default.cloned(),
        })
    }

    fn schema_dispatch(&self, variants: &[StandardSchema]) -> ContractResult<Option<Vec<String>>> {
        if variants.is_empty() {
            return Ok(None);
        }
        let mut ids = BTreeSet::new();
        let mut kind = None;
        for branch in variants {
            let effective = effective_schema(&self.source.schema, branch)?;
            let branch = effective.node;
            let Some(property) = branch
                .properties
                .get("schema")
                .filter(|_| branch.required.contains("schema"))
            else {
                return Ok(None);
            };
            let tag = effective_schema(&self.source.schema, property)?;
            let Some(ScalarLiteral::String(id)) = tag.node.constant.as_ref() else {
                return Ok(None);
            };
            check_supported(branch)?;
            if effective.nullable
                || tag.nullable
                || !alternatives(branch)?.is_empty()
                || branch
                    .instance_types
                    .as_ref()
                    .is_some_and(|types| !matches!(types, InstanceTypes::One(InstanceType::Object)))
                || !self
                    .source
                    .schema
                    .matches_node(property, &ContractValue::String(id.clone()), 0)
            {
                return Err(invalid(
                    "Schema dispatch requires a fixed, non-null schema field on an object.",
                ));
            }
            let Some(&target_kind @ (DescriptionKind::Artifact | DescriptionKind::Request)) =
                self.kinds.get(id.as_str())
            else {
                return Err(invalid(format!(
                    "Schema-dispatched object refers to an unknown artifact or request: {id}"
                )));
            };
            if kind.is_some_and(|kind| kind != target_kind) || !ids.insert(id.clone()) {
                return Err(invalid(
                    "Schema dispatch needs distinct IDs with a single contract kind.",
                ));
            }
            kind = Some(target_kind);
        }
        Ok(Some(ids.into_iter().collect()))
    }

    fn tagged_fields(
        &mut self,
        parent: &str,
        variants: &[StandardSchema],
    ) -> ContractResult<(Vec<FieldDescription>, Vec<Constraint>)> {
        let nodes = variants
            .iter()
            .map(|variant| effective_schema(&self.source.schema, variant).map(|value| value.node))
            .collect::<ContractResult<Vec<_>>>()?;
        let first = nodes[0];
        let (tag, values) = first
            .required
            .iter()
            .find_map(|name| {
                let values: Option<Vec<_>> = nodes
                    .iter()
                    .map(|node| {
                        let field = node
                            .properties
                            .get(name)
                            .filter(|_| node.required.contains(name))?;
                        effective_schema(&self.source.schema, field)
                            .ok()?
                            .node
                            .constant
                            .clone()
                            .filter(|value| matches!(value, ScalarLiteral::String(_)))
                    })
                    .collect();
                values
                    .filter(|values| {
                        values
                            .iter()
                            .enumerate()
                            .all(|(i, value)| !values[..i].contains(value))
                    })
                    .map(|values| (name, values))
            })
            .ok_or_else(|| invalid("Alternatives must have distinct required string tags."))?;
        let mut fields = BTreeMap::new();
        let mut constraints = Vec::new();
        for (node, value) in nodes.iter().zip(&values) {
            check_supported(node)?;
            if !alternatives(node)?.is_empty()
                || node
                    .instance_types
                    .as_ref()
                    .is_some_and(|types| !matches!(types, InstanceTypes::One(InstanceType::Object)))
            {
                return Err(invalid("Tagged alternatives must be plain object schemas."));
            }
            let mut conditional = vec![tag.clone()];
            for (name, schema) in &node.properties {
                if name != tag {
                    conditional.push(name.clone());
                    let required = nodes.iter().all(|node| node.required.contains(name));
                    let field = self.field(parent, name, schema, required)?;
                    if fields.get(name).is_some_and(|previous| previous != &field) {
                        return Err(invalid(format!(
                            "Tagged field has incompatible definitions: {parent}.{name}"
                        )));
                    }
                    fields.insert(name.clone(), field);
                }
            }
            let tag_value =
                serde_json::to_string(value).map_err(|error| invalid(error.to_string()))?;
            let required = node
                .required
                .iter()
                .filter(|name| *name != tag)
                .cloned()
                .collect::<Vec<_>>();
            let permitted = conditional[1..].join(", ");
            let mut description = format!(
                "When {tag} equals {tag_value}, required properties besides {tag}: {}.",
                list_or_none(&required.join(", "))
            );
            if matches!(
                node.additional_properties,
                Some(StandardSchema::Boolean(false))
            ) {
                append(
                    &mut description,
                    &format!("Other permitted properties: {}.", list_or_none(&permitted)),
                );
            }
            append_restrictions(node, &mut description);
            constraints.push(Constraint {
                fields: conditional,
                description,
            });
        }
        let effective = effective_schema(&self.source.schema, &first.properties[tag])?;
        let (mut shape, description) =
            self.shape(&effective, &Location { parent, name: tag }, false, 0)?;
        shape.choices = Some(values);
        let field = FieldDescription {
            name: tag.clone(),
            description: description.unwrap_or_else(|| {
                "Discriminator that selects the applicable field constraints.".to_owned()
            }),
            required: true,
            shape,
            default: None,
        };
        fields.insert(tag.clone(), field);
        Ok((fields.into_values().collect(), constraints))
    }
}

fn list_or_none(value: &str) -> &str {
    if value.is_empty() { "none" } else { value }
}

fn invalid(message: impl Into<String>) -> ContractError {
    ContractError::new("unsupported_discovery_schema", message)
}

fn required_description(description: Option<String>, name: &str) -> ContractResult<String> {
    description
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid(format!("Missing description for {name}.")))
}

fn append(description: &mut String, sentence: &str) {
    if !description.is_empty() {
        description.push(' ');
    }
    description.push_str(sentence);
}

fn effective_schema<'a>(
    document: &'a SchemaDocument,
    mut schema: &'a StandardSchema,
) -> ContractResult<Effective<'a>> {
    let nullable = document.matches_node(schema, &ContractValue::Null, 0);
    let mut result = Effective {
        node: keywords(schema)?,
        name: None,
        nullable,
        description: None,
        default: None,
    };
    for _ in 0..128 {
        let node = keywords(schema)?;
        result.description = result.description.or(node.description.as_deref());
        result.default = result.default.or(node.default_annotation.as_ref());
        let variants = alternatives(node)?;
        let nullable_branch = (variants.len() == 2)
            .then(|| variants.iter().position(is_null))
            .flatten();
        if node.reference.is_none() && nullable_branch.is_none() {
            result.node = node;
            return Ok(result);
        }
        let mut wrapper = node.clone();
        wrapper.title = None;
        wrapper.description = None;
        wrapper.default_annotation = None;
        wrapper.dialect = None;
        wrapper.definitions.clear();
        if let Some(reference) = wrapper.reference.take() {
            if !empty(&wrapper)? {
                return Err(invalid(
                    "Reference siblings contain unsupported restrictions.",
                ));
            }
            result.name = Some(if reference == "#" {
                keywords(document.keywords())?
                    .title
                    .clone()
                    .ok_or_else(|| invalid("Recursive root is missing its schema name."))?
            } else {
                reference
                    .strip_prefix("#/$defs/")
                    .ok_or_else(|| invalid("Expected a local object definition."))?
                    .replace("~1", "/")
                    .replace("~0", "~")
            });
            schema = document.resolve_reference(&reference)?;
            continue;
        }
        if let Some(index) = nullable_branch {
            wrapper.any_of.clear();
            wrapper.one_of.clear();
            if !empty(&wrapper)? {
                return Err(invalid(
                    "Nullable alternatives contain unsupported sibling restrictions.",
                ));
            }
            schema = &variants[1 - index];
        }
    }
    Err(invalid(
        "Schema aliases or nullable wrappers are too deeply nested.",
    ))
}

fn is_null(schema: &StandardSchema) -> bool {
    let Ok(node) = keywords(schema) else {
        return false;
    };
    let mut node = node.clone();
    if !matches!(
        node.instance_types.take(),
        Some(InstanceTypes::One(InstanceType::Null))
    ) {
        return false;
    }
    empty(&node).unwrap_or(false)
}

fn keywords(schema: &StandardSchema) -> ContractResult<&SchemaKeywords> {
    match schema {
        StandardSchema::Object(node) => Ok(node),
        StandardSchema::Boolean(_) => {
            Err(invalid("A boolean schema has no single discoverable type."))
        }
    }
}

fn empty(node: &SchemaKeywords) -> ContractResult<bool> {
    Ok(encode(node)? == b"{}")
}

fn encode(node: &SchemaKeywords) -> ContractResult<Vec<u8>> {
    serde_json::to_vec(node).map_err(|error| invalid(error.to_string()))
}

fn alternatives(node: &SchemaKeywords) -> ContractResult<&[StandardSchema]> {
    match (node.one_of.is_empty(), node.any_of.is_empty()) {
        (_, true) => Ok(&node.one_of),
        (true, false) => Ok(&node.any_of),
        _ => Err(invalid(
            "Multiple alternative keywords on one schema are unsupported.",
        )),
    }
}

fn check_supported(node: &SchemaKeywords) -> ContractResult<()> {
    if !node.all_of.is_empty()
        || node.not.is_some()
        || node.condition.is_some()
        || node.consequence.is_some()
        || node.alternative.is_some()
        || node.property_names.is_some()
        || !node.prefix_items.is_empty()
        || node.contains.is_some()
        || node.min_contains.is_some()
        || node.max_contains.is_some()
        || matches!(
            node.additional_properties,
            Some(StandardSchema::Object(_) | StandardSchema::Boolean(true))
        )
        || node
            .required
            .iter()
            .any(|name| !node.properties.contains_key(name))
    {
        return Err(invalid(
            "Schema contains restrictions outside supported discovery shapes.",
        ));
    }
    Ok(())
}

fn literals(node: &SchemaKeywords) -> ContractResult<Option<Vec<ScalarLiteral>>> {
    match (&node.constant, &node.enum_values) {
        (Some(value), Some(values)) if !values.contains(value) => {
            Err(invalid("Constant contradicts enum values."))
        }
        (Some(value), _) => Ok(Some(vec![value.clone()])),
        (None, Some(values)) if values.is_empty() => Err(invalid("Choices cannot be empty.")),
        (None, values) => Ok(values.clone()),
    }
}

fn literals_for_alternative(node: &SchemaKeywords) -> Option<Vec<ScalarLiteral>> {
    literals(node).ok().flatten()
}

fn literal_type(value: &ScalarLiteral) -> InstanceType {
    match value {
        ScalarLiteral::String(_) => InstanceType::String,
        ScalarLiteral::Boolean(_) => InstanceType::Boolean,
        ScalarLiteral::Integer(_) | ScalarLiteral::Unsigned(_) => InstanceType::Integer,
        ScalarLiteral::Number(_) => InstanceType::Number,
        ScalarLiteral::Null => InstanceType::Null,
    }
}

fn value_type(
    node: &SchemaKeywords,
    literals: Option<&[ScalarLiteral]>,
    variants: &[StandardSchema],
) -> ContractResult<(ValueType, bool, Option<String>)> {
    let mut types: BTreeSet<_> = match &node.instance_types {
        Some(InstanceTypes::One(value)) => BTreeSet::from([*value]),
        Some(InstanceTypes::Many(values)) => values.iter().copied().collect(),
        None if !variants.is_empty() || !node.properties.is_empty() => {
            BTreeSet::from([InstanceType::Object])
        }
        None if let Some(values) = literals => {
            let mut types: BTreeSet<_> = values.iter().map(literal_type).collect();
            if types.contains(&InstanceType::Number) {
                types.remove(&InstanceType::Integer);
            }
            types
        }
        None => return Err(invalid("Schema lacks a discoverable value type.")),
    };
    let nullable = types.remove(&InstanceType::Null);
    if types.len() > 1 || (types.is_empty() && !nullable) {
        return Err(invalid("Only one non-null value type is supported."));
    }
    let instance = types.first().copied().unwrap_or(InstanceType::Null);
    if !variants.is_empty() && instance != InstanceType::Object {
        return Err(invalid("Non-object alternatives are unsupported."));
    }
    if literals.is_some_and(|values| {
        values.iter().any(|value| {
            let actual = literal_type(value);
            if actual == InstanceType::Null {
                return !nullable;
            }
            actual != instance
                && !(instance == InstanceType::Number && actual == InstanceType::Integer)
        })
    }) {
        return Err(invalid("Choices contradict the declared type."));
    }
    let value_type = match instance {
        InstanceType::String => ValueType::String,
        InstanceType::Number | InstanceType::Integer => ValueType::Number,
        InstanceType::Boolean => ValueType::Boolean,
        InstanceType::Object => ValueType::Object,
        InstanceType::Array => ValueType::Array,
        InstanceType::Null => ValueType::Null,
    };
    Ok((
        value_type,
        nullable,
        node.format
            .clone()
            .or_else(|| (instance == InstanceType::Integer).then(|| "integer".to_owned())),
    ))
}

fn append_restrictions(node: &SchemaKeywords, description: &mut String) {
    macro_rules! restriction {
        ($field:ident, $label:literal) => {
            if let Some(value) = &node.$field {
                append(description, &format!(concat!($label, ": {}."), value));
            }
        };
    }
    restriction!(minimum, "Minimum");
    restriction!(maximum, "Maximum");
    restriction!(exclusive_minimum, "Exclusive minimum");
    restriction!(exclusive_maximum, "Exclusive maximum");
    restriction!(multiple_of, "Multiple of");
    restriction!(min_length, "Minimum length");
    restriction!(max_length, "Maximum length");
    restriction!(pattern, "Required pattern");
    restriction!(min_items, "Minimum items");
    restriction!(max_items, "Maximum items");
    restriction!(min_properties, "Minimum properties");
    restriction!(max_properties, "Maximum properties");
    if node.unique_items == Some(true) {
        append(description, "Items must be unique.");
    }
    if matches!(
        node.additional_properties,
        Some(StandardSchema::Boolean(false))
    ) {
        append(description, "Additional properties are forbidden.");
    }
    if node.deprecated == Some(true) {
        append(description, "Deprecated.");
    }
    if node.read_only == Some(true) {
        append(description, "Read-only.");
    }
    if node.write_only == Some(true) {
        append(description, "Write-only.");
    }
}

fn object_identity(
    document: &SchemaDocument,
    node: &SchemaKeywords,
    metadata: bool,
) -> ContractResult<ObjectIdentity> {
    let mut identity = BTreeMap::new();
    collect_identity(document, node, String::new(), &mut identity)?;
    // A metadata-only type cannot be reused as a business object.
    identity.insert("metadata scope".to_owned(), vec![u8::from(metadata)]);
    Ok(identity)
}

fn collect_identity(
    document: &SchemaDocument,
    node: &SchemaKeywords,
    key: String,
    identity: &mut ObjectIdentity,
) -> ContractResult<()> {
    let mut normalized = node.clone();
    normalized.definitions.clear();
    normalized.dialect = None;
    normalized.id = None;
    normalized.title = None;
    for reference in references(&normalized) {
        if !identity.contains_key(reference) {
            identity.insert(reference.to_owned(), Vec::new());
            collect_identity(
                document,
                keywords(document.resolve_reference(reference)?)?,
                reference.to_owned(),
                identity,
            )?;
        }
    }
    identity.insert(key, encode(&normalized)?);
    Ok(())
}

fn references(node: &SchemaKeywords) -> Vec<&str> {
    let mut references: Vec<_> = node.reference.as_deref().into_iter().collect();
    for child in node
        .properties
        .values()
        .chain(&node.all_of)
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
        if let StandardSchema::Object(child) = child {
            references.extend(self::references(child));
        }
    }
    references
}

#[cfg(test)]
mod tests;
