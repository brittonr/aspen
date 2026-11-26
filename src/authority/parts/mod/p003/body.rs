#[cfg(test)]
mod tests {
    type RuntimeValue = crate::runtime::RuntimeValue;

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p002/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/authority/parts/mod/tests/m000/p003/body.rs"));
}
