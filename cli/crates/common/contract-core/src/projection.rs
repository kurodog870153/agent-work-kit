//! Schema-validated field projection directly over typed Serde models.

use std::collections::BTreeSet;

use serde::ser::{self, SerializeMap, SerializeStruct};
use serde::{Serialize, Serializer};

use crate::schema::SchemaDocument;
use crate::{ContractError, ContractResult};

/// Validated root fields to serialize from a typed record.
#[derive(Debug, Clone, Default)]
pub struct FieldProjection {
    fields: BTreeSet<String>,
}

impl FieldProjection {
    /// Select direct object properties without inspecting their child schemas.
    pub fn parse_root(
        schema: &SchemaDocument,
        fields: &str,
        fixed: &[&str],
        excluded_from_all: &[&str],
    ) -> ContractResult<Self> {
        let crate::schema::StandardSchema::Object(root) = schema.keywords() else {
            return Err(ContractError::new(
                "invalid_schema",
                "Expected an object schema.",
            ));
        };
        let requested = comma_values(fields)?;
        if requested.iter().any(|name| name == "all") && fields != "all" {
            return Err(ContractError::new(
                "invalid_request",
                "all must be used alone.",
            ));
        }
        let names: Vec<_> = if requested == ["all"] {
            root.properties
                .keys()
                .map(String::as_str)
                .filter(|name| !excluded_from_all.contains(name))
                .collect()
        } else {
            requested.iter().map(String::as_str).collect()
        };
        let mut projection = Self::default();
        for name in names.into_iter().chain(fixed.iter().copied()) {
            if !root.properties.contains_key(name) {
                return Err(ContractError::new(
                    "invalid_field",
                    "Unknown or invalid root field.",
                ));
            }
            projection.fields.insert(name.to_owned());
        }
        Ok(projection)
    }

    /// Whether the given root field was requested.
    pub fn includes(&self, field: &str) -> bool {
        self.fields.contains(field)
    }

    pub fn project<'a, T: Serialize + ?Sized>(&'a self, value: &'a T) -> Projected<'a, T> {
        Projected {
            value,
            projection: self,
        }
    }
}

/// Parse nonempty comma-separated names in sorted, deduplicated order.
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
    Ok(values.into_iter().collect())
}

/// Borrowed projection of a model; serialization never constructs a JSON tree.
pub struct Projected<'a, T: ?Sized> {
    value: &'a T,
    projection: &'a FieldProjection,
}

impl<T: Serialize + ?Sized> Serialize for Projected<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(Projector {
            inner: serializer,
            projection: self.projection,
        })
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
    type SerializeSeq = ser::Impossible<S::Ok, S::Error>;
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
        _variant: &'static str,
        _value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(ser::Error::custom(
            "Expected an object for root field projection.",
        ))
    }

    fn serialize_seq(self, _length: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(ser::Error::custom(
            "Expected an object for root field projection.",
        ))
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
                .serialize_struct(name, self.projection.fields.len())?,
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
        if self.projection.includes(key) {
            self.inner.serialize_field(key, value)?;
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
        if self.projection.includes(&key) {
            self.inner.serialize_entry(&key, value)?;
        }
        Ok(())
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        self.inner.end()
    }
}

#[cfg(test)]
mod tests;
