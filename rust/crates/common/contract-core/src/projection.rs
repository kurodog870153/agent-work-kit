//! Schema-validated field projection directly over typed Serde models.

use std::collections::{BTreeMap, BTreeSet};

use serde::ser::{self, SerializeMap, SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};

use crate::schema::SchemaDocument;
use crate::{ContractError, ContractResult};

/// A validated tree of requested field paths, containing no record values.
#[derive(Debug, Clone, Default)]
pub struct FieldProjection {
    complete: bool,
    children: BTreeMap<String, FieldProjection>,
}

impl FieldProjection {
    /// Validate all requested paths before any records are serialized.
    /// Domains supply fixed identity fields and any namespace excluded by all.
    pub fn parse(
        schema: &SchemaDocument,
        fields: &str,
        fixed: &[&str],
        excluded_from_all: &[&str],
    ) -> ContractResult<Self> {
        let discovered = schema.fields()?;
        let available: BTreeSet<_> = discovered.iter().map(|field| field.name.as_str()).collect();
        let requested = comma_values(fields)?;
        let mut projection = Self::default();
        let paths: Vec<_> = if requested == ["all"] {
            available
                .iter()
                .copied()
                .filter(|path| !path.contains('.') && !excluded_from_all.contains(path))
                .collect()
        } else {
            requested.iter().map(String::as_str).collect()
        };
        for path in paths.into_iter().chain(fixed.iter().copied()) {
            if !valid_path(path) || !available.contains(path) {
                return Err(ContractError::new(
                    "invalid_field",
                    "Unknown or invalid field path.",
                ));
            }
            projection.insert(path);
        }
        Ok(projection)
    }

    fn insert(&mut self, path: &str) {
        let mut node = self;
        for segment in path.split('.') {
            node = node.children.entry(segment.to_owned()).or_default();
        }
        node.complete = true;
    }

    /// Whether a field or one of its descendants is requested.
    pub fn includes(&self, path: &str) -> bool {
        let mut node = self;
        for segment in path.split('.') {
            if node.complete {
                return true;
            }
            let Some(child) = node.children.get(segment) else {
                return false;
            };
            node = child;
        }
        node.complete || !node.children.is_empty()
    }

    pub fn project<'a, T: Serialize + ?Sized>(&'a self, value: &'a T) -> Projected<'a, T> {
        Projected {
            value,
            projection: self,
        }
    }
}

/// Parse comma-separated names and enforce the exclusive all token.
pub fn comma_values(input: &str) -> ContractResult<Vec<String>> {
    let mut values = BTreeSet::new();
    for part in input.split(',') {
        if part.is_empty() || part.trim() != part {
            return Err(ContractError::new(
                "invalid_request",
                "Expected non-empty comma-separated values.",
            ));
        }
        values.insert(part.to_owned());
    }
    if values.contains("all") && input.split(',').count() != 1 {
        return Err(ContractError::new(
            "invalid_request",
            "all must be used alone.",
        ));
    }
    Ok(values.into_iter().collect())
}

pub(crate) fn valid_path(path: &str) -> bool {
    path.split('.').all(|segment| {
        let mut chars = segment.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Borrowed projection of a model; serialization never constructs a JSON tree.
pub struct Projected<'a, T: ?Sized> {
    value: &'a T,
    projection: &'a FieldProjection,
}

impl<T: Serialize + ?Sized> Serialize for Projected<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.projection.complete {
            self.value.serialize(serializer)
        } else {
            self.value.serialize(Projector {
                inner: serializer,
                projection: self.projection,
            })
        }
    }
}

struct Projector<'a, S> {
    inner: S,
    projection: &'a FieldProjection,
}

struct ObjectProjection<'a, S> {
    inner: S,
    projection: &'a FieldProjection,
    pending_key: Option<String>,
}

struct SequenceProjection<'a, S> {
    inner: S,
    projection: &'a FieldProjection,
}

macro_rules! scalar {
    ($($method:ident($ty:ty)),* $(,)?) => {
        $(fn $method(self, value: $ty) -> Result<Self::Ok, Self::Error> {
            self.inner.$method(value)
        })*
    };
}

impl<'a, S: Serializer> Serializer for Projector<'a, S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeSeq = SequenceProjection<'a, S::SerializeSeq>;
    type SerializeTuple = ser::Impossible<S::Ok, S::Error>;
    type SerializeTupleStruct = ser::Impossible<S::Ok, S::Error>;
    type SerializeTupleVariant = ser::Impossible<S::Ok, S::Error>;
    type SerializeMap = ObjectProjection<'a, S::SerializeMap>;
    type SerializeStruct = ObjectProjection<'a, S::SerializeStruct>;
    type SerializeStructVariant = ser::Impossible<S::Ok, S::Error>;

    scalar!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_i128(i128),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_u128(u128),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8])
    );

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_none()
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit()
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_struct(name)
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_variant(name, index, variant)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_some(&self.projection.project(value))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner
            .serialize_newtype_struct(name, &self.projection.project(value))
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        let mut map = self.inner.serialize_map(None)?;
        if let Some(projection) = self.projection.children.get(variant) {
            map.serialize_entry(variant, &projection.project(value))?;
        }
        map.end()
    }
    fn serialize_seq(self, length: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Ok(SequenceProjection {
            inner: self.inner.serialize_seq(length)?,
            projection: self.projection,
        })
    }
    fn serialize_map(self, _length: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Ok(ObjectProjection {
            inner: self.inner.serialize_map(None)?,
            projection: self.projection,
            pending_key: None,
        })
    }
    fn serialize_struct(
        self,
        name: &'static str,
        _length: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Ok(ObjectProjection {
            inner: self
                .inner
                .serialize_struct(name, self.projection.children.len())?,
            projection: self.projection,
            pending_key: None,
        })
    }
    fn serialize_tuple(self, _length: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(ser::Error::custom("Array indices cannot be projected."))
    }
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _length: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(ser::Error::custom("Tuple fields cannot be projected."))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _length: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(ser::Error::custom(
            "Tuple variant fields cannot be projected.",
        ))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _length: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(ser::Error::custom(
            "Externally tagged struct variants cannot be projected.",
        ))
    }
    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

impl<S: SerializeStruct> SerializeStruct for ObjectProjection<'_, S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), S::Error> {
        if let Some(projection) = self.projection.children.get(key) {
            self.inner
                .serialize_field(key, &projection.project(value))?;
        }
        Ok(())
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        self.inner.end()
    }
}

impl<S: SerializeMap> SerializeMap for ObjectProjection<'_, S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), S::Error> {
        let encoded = serde_json::to_vec(key).map_err(ser::Error::custom)?;
        self.pending_key =
            Some(serde_json::from_slice::<String>(&encoded).map_err(ser::Error::custom)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), S::Error> {
        let key = self
            .pending_key
            .take()
            .ok_or_else(|| ser::Error::custom("Missing object key."))?;
        if let Some(projection) = self.projection.children.get(&key) {
            self.inner
                .serialize_entry(&key, &projection.project(value))?;
        }
        Ok(())
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        self.inner.end()
    }
}

impl<S: SerializeSeq> SerializeSeq for SequenceProjection<'_, S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), S::Error> {
        self.inner
            .serialize_element(&self.projection.project(value))
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        self.inner.end()
    }
}

#[cfg(test)]
mod tests;
