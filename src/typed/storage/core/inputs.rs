use super::*;

pub(super) struct ReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) storage_ref: Option<&'a str>,
    pub(super) namespace: Option<&'a str>,
    pub(super) key: Option<&'a str>,
    pub(super) schema_ref: Option<&'a str>,
    pub(super) value_ref: Option<&'a str>,
    pub(super) effect: &'a EffectEvidence,
    pub(super) checks: Vec<(&'a str, &'a str)>,
    pub(super) details: Vec<IoValue>,
}

pub(super) struct DenialReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) storage_ref: Option<&'a str>,
    pub(super) namespace: Option<&'a str>,
    pub(super) key: Option<&'a str>,
    pub(super) schema_ref: Option<&'a str>,
    pub(super) value_ref: Option<&'a str>,
    pub(super) reason: String,
    pub(super) checks: Vec<(&'a str, &'a str)>,
    pub(super) details: Vec<IoValue>,
}

pub(super) struct PayloadParts {
    pub(super) value: IoValue,
    pub(super) details: Vec<IoValue>,
}

pub(super) struct PersistInput<'a> {
    pub(super) root: &'a Path,
    pub(super) storage_key: &'a str,
    pub(super) storage_ref: &'a str,
    pub(super) typed_ref_value: &'a IoValue,
    pub(super) value_ref: &'a str,
    pub(super) value_bytes: &'a [u8],
    pub(super) receipt_value: &'a IoValue,
}

pub(super) struct EntryInput<'a> {
    pub(super) input: &'a PutInput,
    pub(super) schema_ref: &'a str,
    pub(super) value_ref: &'a str,
    pub(super) payload: &'a IoValue,
    pub(super) revision: u64,
    pub(super) effect_handle_ref: &'a str,
}
