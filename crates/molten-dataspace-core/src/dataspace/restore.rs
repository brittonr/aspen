//! Snapshot restore: the bounds and facet-tree invariants a restorable snapshot keeps.

use super::MAX_FACET_DEPTH;
use super::MAX_FACETS;
use super::MAX_SNAPSHOT_ENTRIES;
use super::RuntimeSnapshot;
use super::RuntimeState;
use super::facets::validate_facet_token;
use crate::error::DataspaceError;
use crate::error::Result;
use crate::turn::RuntimeFacet;
use crate::turn::RuntimeFacetState;

fn snapshot_error(message: &str) -> DataspaceError {
    DataspaceError::Snapshot(message.to_string())
}

impl RuntimeState {
    /// Reconstruct committed state only. This does not restore authority, activate handlers, run
    /// facet cleanup, or replay outstanding effects.
    pub fn from_snapshot(snapshot: RuntimeSnapshot) -> Result<Self> {
        snapshot.validate_for_restore()?;
        let mut state = Self::new(snapshot.rng_state);
        state.overwrite_from_snapshot(snapshot);
        Ok(state)
    }
}

impl RuntimeSnapshot {
    fn exceeds_restore_bounds(&self) -> bool {
        self.rng_state == 0
            || self.facets.len() > MAX_FACETS
            || self.logical_time == u64::MAX
            || self.effect_sequence == u64::MAX
            || self.messages.len() > MAX_SNAPSHOT_ENTRIES
            || self.assertions.len() > MAX_SNAPSHOT_ENTRIES
            || self.observers.len() > MAX_SNAPSHOT_ENTRIES
    }

    pub fn validate_for_restore(&self) -> Result<()> {
        if self.exceeds_restore_bounds() {
            return Err(snapshot_error("invalid runtime snapshot RNG, exhausted counter or collection bound"));
        }
        for (key, facet) in &self.facets {
            self.validate_facet_entry(key, facet)?;
        }
        for assertion in &self.assertions {
            if let Some(facet) = &assertion.facet {
                self.require_running_facet(&assertion.actor, facet)?;
            }
        }
        for observer in &self.observers {
            if let Some(facet) = &observer.facet {
                self.require_running_facet(&observer.actor, facet)?;
            }
        }
        Ok(())
    }

    fn validate_facet_entry(&self, key: &str, facet: &RuntimeFacet) -> Result<()> {
        validate_facet_token("facet id", key)?;
        if key != facet.facet_id {
            return Err(snapshot_error("runtime snapshot facet key mismatch"));
        }
        if let Some(handler) = &facet.stop_handler_ref {
            validate_facet_token("facet stop handler", handler)?;
        }
        self.validate_facet_ancestry(key, facet)
    }

    fn validate_facet_ancestry(&self, key: &str, facet: &RuntimeFacet) -> Result<()> {
        let mut cursor = facet.parent.as_ref();
        let mut depth = 1;
        while let Some(parent_id) = cursor {
            depth += 1;
            if depth > MAX_FACET_DEPTH || parent_id == key {
                return Err(snapshot_error("runtime snapshot facet cycle or depth exceeded"));
            }
            let parent =
                self.facets.get(parent_id).ok_or_else(|| snapshot_error("runtime snapshot missing parent facet"))?;
            let is_running_under_stopped =
                facet.state == RuntimeFacetState::Running && parent.state != RuntimeFacetState::Running;
            if parent.actor != facet.actor || is_running_under_stopped {
                return Err(snapshot_error("runtime snapshot invalid parent ownership/state"));
            }
            cursor = parent.parent.as_ref();
        }
        Ok(())
    }

    fn require_running_facet(&self, actor: &str, id: &str) -> Result<()> {
        let facet = self.facets.get(id).ok_or_else(|| snapshot_error("runtime snapshot scope facet missing"))?;
        if facet.actor != actor || facet.state != RuntimeFacetState::Running {
            return Err(snapshot_error("runtime snapshot scope facet ownership/state mismatch"));
        }
        Ok(())
    }
}
