//! A payload field that keeps three states apart: the producer never wrote
//! the key, wrote an explicit `null`, or wrote a value. The backend leaves out
//! what it does not know and the preview mock writes `null` in places; the
//! old UI reads both as unknown, but a payload read and written again must
//! keep the key set it had (JSON form fidelity).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Field<T> {
    /// The key is not there (a mistyped value reads the same way).
    #[default]
    Missing,
    /// The key is there, with an explicit `null`.
    Null,
    Value(T),
}

impl<T> Field<T> {
    /// For `skip_serializing_if`: only a missing key stays out of the JSON.
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// The value; `null` and a missing key both read as unknown.
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }

    /// Whether there is a value (`null` and a missing key are none).
    pub fn is_some(&self) -> bool {
        matches!(self, Self::Value(_))
    }

    /// `Option::as_ref` over the value: `null` and a missing key are `None`.
    pub fn as_ref(&self) -> Option<&T> {
        self.value()
    }

    /// `Option::as_deref` over the value (a string as `&str`, a list as a
    /// slice).
    pub fn as_deref(&self) -> Option<&T::Target>
    where
        T: std::ops::Deref,
    {
        self.value().map(|value| &**value)
    }

    /// The value as a zero-or-one item iterator, like `Option::iter`.
    pub fn iter(&self) -> std::option::IntoIter<&T> {
        self.value().into_iter()
    }

    /// The tolerant reader behind the lenient field types: `null` is kept as
    /// `null`, a value `read` accepts is the value, anything else reads as a
    /// key that was not there.
    pub fn read<'de, D: Deserializer<'de>>(
        deserializer: D,
        read: impl Fn(&Value) -> Option<T>,
    ) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        Ok(match &raw {
            Value::Null => Self::Null,
            other => read(other).map_or(Self::Missing, Self::Value),
        })
    }
}

impl<T: Copy> Field<T> {
    pub fn get(&self) -> Option<T> {
        self.value().copied()
    }
}

impl Field<String> {
    pub fn as_str(&self) -> Option<&str> {
        self.value().map(String::as_str)
    }
}

impl<T> From<Option<T>> for Field<T> {
    /// `None` is a key that was not written.
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Missing, Self::Value)
    }
}

impl<T: Serialize> Serialize for Field<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Value(value) => value.serialize(serializer),
            _ => serializer.serialize_none(),
        }
    }
}

/// The `serialize_with` of the tolerant field types: writes the value as it
/// is, and `null` for a missing key or an explicit `null` (the `skip_serializing_if`
/// of the owning fields keeps a missing key out entirely). Pair it with a
/// module's own tolerant `deserialize` where the plain `Deserialize` of
/// `Field<T>` would reject a mistyped value instead of reading it as missing.
pub fn serialize_value<T: Serialize, S: Serializer>(
    value: &Field<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.serialize(serializer)
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Field<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<T>::deserialize(deserializer)?.map_or(Self::Null, Self::Value))
    }
}
