use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BoundaryFieldKind {
    SchemaId,
    AnyRecord,
    AnySequenceRecord,
    ChainRecord,
    ChecksRecord,
    ConformanceRecord,
    DecisionRecord,
    FileRefsRecord,
    HostcallDescriptorsRecord,
    NonEmptyRefSequenceRecord,
    NonEmptyStringRecord,
    ObjectRecord,
    OptionalRefRecord,
    RefAndStringRecord,
    RefRecord,
    RefSequenceRecord,
    StableIdRecord,
    StringAndRefRecord,
    StringRecord,
    StringSequenceRecord,
    UniqueRefSequenceRecord,
    UniqueStringSequenceRecord,
    TwoRefsRecord,
    U64Record,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryFieldSpec {
    pub label: &'static str,
    pub kind: BoundaryFieldKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundarySchemaSpec {
    pub family: &'static str,
    pub version: &'static str,
    pub record_label: &'static str,
    pub schema_id: &'static str,
    pub fields: &'static [BoundaryFieldSpec],
}

impl BoundarySchemaSpec {
    pub fn arity(&self) -> Result<u64> {
        crate::bounded::u64_from_usize(self.fields.len(), "boundary schema arity")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundarySchemaValidation {
    pub family: String,
    pub schema_ref: ContentRef,
    pub value_ref: ContentRef,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryReport {
    pub family: String,
    pub schema_ref: ContentRef,
    pub input_bytes_ref: ContentRef,
    pub decoded_value_ref: ContentRef,
    pub typed_value_ref: ContentRef,
    pub decision: String,
    pub diagnostics: Vec<String>,
}
