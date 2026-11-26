include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p003/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p007/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p008/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p009/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p010/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p011/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/p012/body.rs"));
#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/vm/parts/validation/tests/m000/p002/body.rs"));
}
