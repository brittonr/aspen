mod kernel;

pub(crate) use kernel::evidence_failure;

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/mod/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/mod/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/mod/p002/body.rs"));
