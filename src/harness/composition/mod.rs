pub use molten_composition_core::judgment::PropertyOutcome;
pub use molten_composition_core::judgment::ServiceProperty;
pub use molten_composition_core::judgment::ServiceRole;
pub use molten_composition_core::judgment::evaluate_properties;
pub use molten_composition_core::quantum::SaturatingWork;
pub use molten_composition_core::quantum::SaturationSlice;
pub use molten_composition_core::vocabulary::FailureScenario;
pub use molten_composition_core::vocabulary::ScenarioFacts;
pub use molten_composition_core::vocabulary::ScenarioVariant;
use molten_core::system_extension::*;

mod catalog;
mod fixtures;
mod pacing;
mod scenarios;
#[path = "upgrade.rs"]
mod upgrade;

pub use self::catalog::*;
pub(crate) use self::fixtures::*;
pub use self::pacing::*;
pub use self::scenarios::*;
