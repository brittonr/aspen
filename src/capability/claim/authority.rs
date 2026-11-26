include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p003/body.rs"));

#[cfg(test)]
#[path = "authority/kind_tests.rs"]
mod kind_tests;
