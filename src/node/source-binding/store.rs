//! The Nix store facts source-binding shells consume. `process::Verifier` is the live
//! implementation; tests supply recorded facts.

pub(super) trait Store {
    /// Opens one exact immutable output for reading.
    fn open(&self, output: &std::path::Path) -> crate::error::Result<cap_std::fs::Dir>;

    /// Requires an output signature by the selected key and an intact store copy, and returns every
    /// path of the output's recorded closure, the output included.
    fn authenticate(&self, output: &std::path::Path) -> crate::error::Result<Vec<String>>;

    /// One `blake3:` NAR identity per path, in argument order.
    fn nar_refs(&self, paths: &[std::path::PathBuf]) -> crate::error::Result<Vec<String>>;

    /// Rebuilds every output of one derivation and requires each to equal its registered bytes.
    fn rebuild(&self, derivation: &str) -> crate::error::Result<()>;
}
