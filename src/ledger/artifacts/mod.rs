mod core;
mod runtime;

pub(super) const ARTIFACT_KIND_TABLES: &[&[(&str, &str)]] = &[
    self::core::CORE_ARTIFACT_KIND_RECORDS,
    self::runtime::RUNTIME_ARTIFACT_KIND_RECORDS,
];
