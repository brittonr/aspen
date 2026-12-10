fn write_explicit_bundle_output(out: &std::path::Path, bundle: &preserves::IOValue) -> crate::error::Result<()> {
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(crate::error::Failure::from)?;
    }
    std::fs::write(out, crate::preserves_rail::to_text(bundle)?).map_err(crate::error::Failure::from)
}

#[path = "parts/exchange/p004/body.rs"]
mod bundle_parts;
#[path = "parts/exchange/p001/body.rs"]
mod chain;
#[path = "parts/exchange/p000/body.rs"]
mod repro;
#[path = "parts/exchange/p002/body.rs"]
mod verify;
#[path = "parts/exchange/p003/body.rs"]
mod wire;

use self::bundle_parts::*;
pub use self::chain::*;
pub use self::repro::*;
use self::verify::*;
use self::wire::*;

#[cfg(test)]
#[path = "exchange/tests/mod.rs"]
mod tests;
