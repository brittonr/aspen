pub use molten_dataspace_core::turn::RuntimeFacetState;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeFacet {
    pub facet_id: String,
    pub actor: String,
    pub parent: Option<String>,
    pub state: RuntimeFacetState,
    pub stop_handler_ref: Option<String>,
}

impl RuntimeFacet {
    pub fn to_value(&self) -> IoValue {
        record("runtime-facet-v1", vec![
            string(&self.facet_id),
            string(&self.actor),
            string(self.parent.as_deref().unwrap_or("")),
            string(self.state.as_str()),
            string(self.stop_handler_ref.as_deref().unwrap_or("")),
        ])
    }

    pub fn facet_ref(&self) -> Result<String> {
        canonical_hash(&self.to_value())
    }
}
