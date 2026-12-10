use super::*;

#[path = "replay/builders.rs"]
mod builders;
#[path = "replay/bundles.rs"]
mod bundles;
#[path = "suite/contracts.rs"]
mod contracts;
#[path = "suite/coverage.rs"]
mod coverage;
#[path = "suite/grants.rs"]
mod grants;
#[path = "suite/isolation.rs"]
mod isolation;
#[path = "replay/modules.rs"]
mod modules;
#[path = "replay/quotas.rs"]
mod quotas;
#[path = "suite/screening.rs"]
mod screening;
#[path = "replay/scripts.rs"]
mod scripts;
#[path = "replay/scrubbing.rs"]
mod scrubbing;
#[path = "suite/support.rs"]
mod support;
#[path = "suite/variants.rs"]
mod variants;

use self::support::*;
