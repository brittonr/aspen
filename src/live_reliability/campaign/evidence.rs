#[path = "evidence/bundle.rs"]
pub mod bundle;
#[cfg(test)]
#[path = "evidence/bundletests.rs"]
pub(super) mod bundletests;
#[path = "evidence/classes.rs"]
pub mod classes;
#[path = "evidence/coverage.rs"]
pub mod coverage;
#[cfg(test)]
#[path = "evidence/coveragetests.rs"]
pub(super) mod coveragetests;
