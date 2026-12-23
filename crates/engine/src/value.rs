//! What a handler gives back, as plain data, and the way back.

use serde::{Deserialize, Serialize};
use windows::Foundation::{IPropertyValue, PropertyType, PropertyValue};
use windows_collections::{IVector, IVectorView};
use windows_core::{HSTRING, IInspectable, Interface};

use crate::item::ISettingItem;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "lowercase")]
pub enum Val {
    None,
    Bool(bool),
    Int(i64),
    Num(f64),
    Text(String),
    List(Vec<Val>),
    /// A setting inside a collection (one app of a permission page, one sound device).
    Item(Box<crate::Reading>),
    /// Something else, by its class name.
    Other(String),
}

const LIST_MAX: u32 = 400;

pub fn read(v: &IInspectable, depth: u8) -> Val {
    if let Ok(p) = v.cast::<IPropertyValue>() {
        let r = match p.Type().unwrap_or(PropertyType::Empty) {
            PropertyType::Boolean => p.GetBoolean().map(Val::Bool),
            PropertyType::UInt8 => p.GetUInt8().map(|n| Val::Int(n as i64)),
            PropertyType::Int16 => p.GetInt16().map(|n| Val::Int(n as i64)),
            PropertyType::UInt16 => p.GetUInt16().map(|n| Val::Int(n as i64)),
            PropertyType::Int32 => p.GetInt32().map(|n| Val::Int(n as i64)),
            PropertyType::UInt32 => p.GetUInt32().map(|n| Val::Int(n as i64)),
            PropertyType::Int64 => p.GetInt64().map(Val::Int),
            PropertyType::UInt64 => p.GetUInt64().map(|n| Val::Int(n as i64)),
            PropertyType::Single => p.GetSingle().map(|n| Val::Num(n as f64)),
            PropertyType::Double => p.GetDouble().map(Val::Num),
            PropertyType::String => p.GetString().map(|s| Val::Text(s.to_string())),
            PropertyType::Empty => return Val::None,
            t => return Val::Other(format!("PropertyType {}", t.0)),
        };
        return r.unwrap_or_else(|e| Val::Other(e.message()));
    }
    if let Ok(i) = v.cast::<ISettingItem>() {
        return if depth == 0 { Val::None } else { Val::Item(Box::new(crate::describe(&i, "", depth - 1))) };
    }
    if let Ok(l) = v.cast::<IVector<ISettingItem>>() {
        return if depth == 0 {
            Val::None
        } else {
            let items = (0..l.Size().unwrap_or(0).min(LIST_MAX)).filter_map(|i| l.GetAt(i).ok());
            Val::List(items.map(|x| Val::Item(Box::new(crate::describe(&x, "", depth - 1)))).collect())
        };
    }
    if let Ok(l) = v.cast::<IVector<IInspectable>>() {
        return Val::List((0..l.Size().unwrap_or(0).min(LIST_MAX)).filter_map(|i| l.GetAt(i).ok()).map(|x| read(&x, depth)).collect());
    }
    if let Ok(l) = v.cast::<IVectorView<IInspectable>>() {
        return Val::List((0..l.Size().unwrap_or(0).min(LIST_MAX)).filter_map(|i| l.GetAt(i).ok()).map(|x| read(&x, depth)).collect());
    }
    Val::Other(v.GetRuntimeClassName().map(|s| s.to_string()).unwrap_or_default())
}

/// `new` in the same type the handler itself uses for `old` (a handler that keeps a UInt32 refuses an Int32).
pub fn write_like(old: Option<&IInspectable>, new: &Val) -> windows_core::Result<IInspectable> {
    let kind = old.and_then(|o| o.cast::<IPropertyValue>().ok()).and_then(|p| p.Type().ok());
    let bad = || windows_core::Error::new(windows_core::HRESULT(0x80070057u32 as i32), "this value cannot be written");
    let num = match new {
        Val::Int(n) => Some(*n as f64),
        Val::Num(n) => Some(*n),
        _ => None,
    };
    match (kind, new, num) {
        (Some(PropertyType::Boolean) | None, Val::Bool(b), _) => PropertyValue::CreateBoolean(*b),
        (Some(PropertyType::String) | None, Val::Text(s), _) => PropertyValue::CreateString(&HSTRING::from(s)),
        (Some(PropertyType::UInt8), _, Some(n)) => PropertyValue::CreateUInt8(n as u8),
        (Some(PropertyType::Int16), _, Some(n)) => PropertyValue::CreateInt16(n as i16),
        (Some(PropertyType::UInt16), _, Some(n)) => PropertyValue::CreateUInt16(n as u16),
        (Some(PropertyType::Int32), _, Some(n)) => PropertyValue::CreateInt32(n as i32),
        (Some(PropertyType::UInt32), _, Some(n)) => PropertyValue::CreateUInt32(n as u32),
        (Some(PropertyType::Int64), _, Some(n)) => PropertyValue::CreateInt64(n as i64),
        (Some(PropertyType::UInt64), _, Some(n)) => PropertyValue::CreateUInt64(n as u64),
        (Some(PropertyType::Single), _, Some(n)) => PropertyValue::CreateSingle(n as f32),
        (Some(PropertyType::Double), _, Some(n)) => PropertyValue::CreateDouble(n),
        _ => Err(bad()),
    }
}
