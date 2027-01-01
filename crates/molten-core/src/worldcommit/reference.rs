macro_rules! digest_reference {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(CanonicalDigest);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, RevisionPointerError> {
                CanonicalDigest::new(value).map(Self)
            }

            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

mod constants;
mod digests;
mod slots;

pub use constants::*;
pub use digests::*;
pub use slots::*;
