use super::super::*;

#[path = "parts/service/ingress.rs"]
mod ingress;
#[path = "parts/service/material.rs"]
mod material;
#[path = "parts/service/supervisor.rs"]
mod supervisor;
#[path = "parts/service/types.rs"]
mod types;

use self::ingress::*;
pub use self::material::Replacement;
pub use self::types::AdmissionSet;
pub use self::types::CanonicalStatus;
pub use self::types::Client;
pub use self::types::Failure;
pub use self::types::IngressResult;
pub use self::types::NativeServiceIngressPort;
pub use self::types::Supervisor;
use self::types::*;
