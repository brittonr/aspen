use crate::*;

pub fn symbol(name: &'static str) -> IoValue {
    IoValue::symbol(name)
}

pub fn string(value: impl AsRef<str>) -> IoValue {
    IoValue::new(value.as_ref().to_owned())
}

pub fn u64_value(value: u64) -> IoValue {
    IoValue::new(value)
}

pub fn true_value() -> IoValue {
    IoValue::new(true)
}

pub fn false_value() -> IoValue {
    IoValue::new(false)
}

pub fn bool_value(value: BooleanAtom) -> IoValue {
    match value {
        BooleanAtom::False => false_value(),
        BooleanAtom::True => true_value(),
    }
}

pub fn sequence(values: Vec<IoValue>) -> IoValue {
    IoValue::new(values)
}

pub fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    IoValue::record(symbol(label), fields)
}

pub fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    IoValue::from(value.clone())
}
