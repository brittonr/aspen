//! Candidate bundle export and verification over an artifact store root.

mod copying;
pub(super) mod inspection;
mod layout;
mod seal;
pub(super) mod shipping;

/// Materializes a text member at the bundle-relative `path`.
pub(super) fn write_member(
    root: &crate::local_store::ArtifactStoreRoot,
    path: &str,
    text: String,
) -> crate::failures::Result<()> {
    layout::write_text(root, &layout::bundle_path(path)?, text)
}
