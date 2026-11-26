#[cfg(test)]
mod tests {
    use molten_capability_authority_core::actions::EFFECT_PROFILE_INTEGRATION_EVAL_CACHE;

    use crate::preserves_rail::canonical_hash;
    use crate::preserves_rail::record;
    use crate::preserves_rail::string;

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p005/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p002/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p003/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/effects/parts/mod/tests/m000/p004/body.rs"));
}
