fn write_explicit_bundle_output(out: &std::path::Path, bundle: &preserves::IOValue) -> crate::failures::Result<()> {
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    }
    std::fs::write(out, crate::codec::to_text(bundle)?).map_err(crate::failures::Failure::from)
}

#[path = "exchange/bundleparts.rs"]
mod bundleparts;
#[path = "exchange/chain.rs"]
mod chain;
#[path = "exchange/receipts.rs"]
mod receipts;
#[path = "exchange/repro.rs"]
mod repro;
#[path = "exchange/verify.rs"]
mod verify;
#[path = "exchange/wire.rs"]
mod wire;

use self::bundleparts::*;
pub use self::chain::*;
use self::receipts::*;
pub use self::repro::*;
use self::verify::*;
use self::wire::*;

#[cfg(test)]
#[path = "exchange/tests/mod.rs"]
mod tests;
