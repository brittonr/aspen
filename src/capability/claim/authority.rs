include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/capability/claim/parts/authority/p003/body.rs"));

#[cfg(test)]
#[path = "authority/binding/tests.rs"]
mod binding;
