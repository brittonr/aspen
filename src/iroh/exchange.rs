mod exchange {
    fn write_explicit_bundle_output(out: &std::path::Path, bundle: &preserves::IOValue) -> crate::failures::Result<()> {
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
        }
        std::fs::write(out, crate::codec::to_text(bundle)?).map_err(crate::failures::Failure::from)
    }

    mod bundleparts;
    mod chain;
    mod receipts;
    mod repro;
    mod verify;
    mod wire;

    use self::bundleparts::*;
    pub use self::chain::*;
    use self::receipts::*;
    pub use self::repro::*;
    use self::verify::*;
    use self::wire::*;

    #[cfg(test)]
    mod tests;
}

pub use self::exchange::*;
