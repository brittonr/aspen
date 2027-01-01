#[path = "dataspace"]
pub(crate) mod meshbody {
    #[path = "federated/mod.rs"]
    mod meshfed;
    #[path = "close.rs"]
    mod teardown;
    pub mod federated {
        pub use super::meshfed::*;
    }
    #[path = "session.rs"]
    mod channel;
    pub(crate) mod ingress;
    #[path = "recorded.rs"]
    mod logged;
    mod recordedstore;
    mod sessionexports;
    mod types;
    pub(crate) mod wire;
    mod wireexports;

    pub use self::sessionexports::*;
    use self::wire::decode::*;
    pub use self::wireexports::*;

    #[cfg(test)]
    mod tests;

    #[cfg(test)]
    #[path = "recordedtests/mod.rs"]
    mod recorded_session_tests;
}
pub use self::meshbody::*;
