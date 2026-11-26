#[cfg(test)]
mod tests {
    use molten_capability_authority_core::delegation::AUTHORITY_DEFAULT_GRANT_EPOCH;

    use crate::preserves_rail::canonical_hash;
    use crate::preserves_rail::record;
    use crate::preserves_rail::string;

    type RuntimeValue = crate::runtime::RuntimeValue;

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p002/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p003/body.rs"));
}
