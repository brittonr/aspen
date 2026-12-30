#[path = "exchange"]
mod linkbody {
    fn write_explicit_bundle_output(out: &std::path::Path, bundle: &preserves::IOValue) -> crate::failures::Result<()> {
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
        }
        std::fs::write(out, crate::codec::to_text(bundle)?).map_err(crate::failures::Failure::from)
    }

    mod bundleparts;
    #[path = "repro.rs"]
    mod bundles;
    #[path = "chain.rs"]
    mod links;
    mod receipts;
    mod verify;
    mod wire;

    use self::bundleparts::*;
    pub use self::bundles::*;
    pub use self::links::*;
    use self::receipts::*;
    use self::verify::*;
    use self::wire::*;

    #[cfg(test)]
    mod tests;
}

pub use self::linkbody::*;
