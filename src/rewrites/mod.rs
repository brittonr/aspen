type IoValue = preserves::IOValue;
type OrderedSet<T> = std::collections::BTreeSet<T>;
type Path = std::path::Path;
type CompoundClass = preserves::CompoundClass;
type Record<T> = preserves::Record<T>;
type Value<T> = preserves::Value<T>;
type ValueClass = preserves::ValueClass;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;

use preserves::ValueImpl;

mod apply;
mod codec;
mod preview;
#[cfg(test)]
mod tests;
mod traversal;
mod upgrade;
mod values;

pub use self::apply::RewriteUpgradePlanInput;
pub use self::apply::apply;
pub use self::apply::parse_rewrite_receipt;
pub use self::apply::rewrite_query_value;
pub use self::apply::rewrite_summary;
pub use self::preview::RewriteApply;
pub use self::preview::RewriteBinding;
pub use self::preview::RewriteDiff;
pub use self::preview::RewriteInstalledArtifact;
pub use self::preview::RewriteMatch;
pub use self::preview::RewritePattern;
pub use self::preview::RewritePlanInput;
pub use self::preview::RewritePreview;
pub use self::preview::RewriteQuery;
pub use self::preview::RewriteQueryInput;
pub use self::preview::RewriteReceipt;
pub use self::preview::RewriteReplacement;
pub use self::preview::TOOL_VERSION;
pub use self::preview::default_local_ref;
pub use self::preview::find;
pub use self::preview::preview;
pub use self::upgrade::apply_with_upgrade_plan;

fn bool_value(value: bool) -> IoValue {
    crate::preserves_rail::bool_value(value)
}

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

fn to_text(value: &IoValue) -> Result<String> {
    crate::preserves_rail::to_text(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    crate::preserves_rail::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

const MAX_REWRITE_ITEMS: usize = 4_096;
const _: () = assert!(MAX_REWRITE_ITEMS > 0);
