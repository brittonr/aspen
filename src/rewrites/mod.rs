type IoValue = preserves::IOValue;
type OrderedSet<T> = std::collections::BTreeSet<T>;
type Path = std::path::Path;
type CompoundClass = preserves::CompoundClass;
type Record<T> = preserves::Record<T>;
type Value<T> = preserves::Value<T>;
type ValueClass = preserves::ValueClass;
type MoltenError = crate::failures::Failure;
type Result<T> = crate::failures::Result<T>;

use preserves::ValueImpl;

mod codec;
#[path = "apply.rs"]
mod commit;
#[path = "preview.rs"]
mod dryrun;
#[path = "upgrade.rs"]
mod migrate;
#[cfg(test)]
mod tests;
mod values;
#[path = "traversal.rs"]
mod walk;

pub use self::commit::RewriteUpgradePlanInput;
pub use self::commit::apply;
pub use self::commit::parse_rewrite_receipt;
pub use self::commit::rewrite_query_value;
pub use self::commit::rewrite_summary;
pub use self::dryrun::RewriteApply;
pub use self::dryrun::RewriteBinding;
pub use self::dryrun::RewriteDiff;
pub use self::dryrun::RewriteInstalledArtifact;
pub use self::dryrun::RewriteMatch;
pub use self::dryrun::RewritePattern;
pub use self::dryrun::RewritePlanInput;
pub use self::dryrun::RewritePreview;
pub use self::dryrun::RewriteQuery;
pub use self::dryrun::RewriteQueryInput;
pub use self::dryrun::RewriteReceipt;
pub use self::dryrun::RewriteReplacement;
pub use self::dryrun::TOOL_VERSION;
pub use self::dryrun::default_local_ref;
pub use self::dryrun::find;
pub use self::dryrun::preview;
pub use self::migrate::apply_with_upgrade_plan;

fn bool_value(value: bool) -> IoValue {
    crate::codec::bool_value(crate::codec::BooleanAtom::from(value))
}

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

fn to_text(value: &IoValue) -> Result<String> {
    crate::codec::to_text(value)
}

fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

const MAX_REWRITE_ITEMS: usize = 4_096;
const _: () = assert!(MAX_REWRITE_ITEMS > 0);
