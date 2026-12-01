include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p000/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p001/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p004/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p002/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p005/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p003/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p006/body.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/fabric_transport/cross_process/iroh/parts/shell/p007/body.rs"
));

#[path = "direct.rs"]
pub mod direct;
