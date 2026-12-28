use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;

pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
    Val(Value),
    Raw(Box<RawValue>),
}

impl Serialize for J {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            J::Null => serializer.serialize_unit(),
            J::Bool(value) => serializer.serialize_bool(*value),
            J::Int(value) => serializer.serialize_i64(*value),
            J::Num(value) if value.fract() == 0.0 && value.abs() < 9e15 => serializer.serialize_i64(*value as i64),
            J::Num(value) => serializer.serialize_f64(*value),
            J::Str(value) => serializer.serialize_str(value),
            J::Arr(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            J::Obj(pairs) => {
                let mut map = serializer.serialize_map(Some(pairs.len()))?;
                for (key, value) in pairs {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
            J::Val(value) => value.serialize(serializer),
            J::Raw(raw) => raw.serialize(serializer),
        }
    }
}

pub fn obj(pairs: Vec<(&str, J)>) -> J {
    J::Obj(pairs.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
}

pub fn text(value: &str) -> J {
    J::Str(value.to_string())
}

pub fn strings(items: &[String]) -> J {
    J::Arr(items.iter().map(|item| J::Str(item.clone())).collect())
}

pub fn raw<T: Serialize>(value: &T) -> J {
    match serde_json::to_string(value).ok().and_then(|body| RawValue::from_string(body).ok()) {
        Some(parsed) => J::Raw(parsed),
        None => J::Null,
    }
}

pub fn render(value: &J) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
}
