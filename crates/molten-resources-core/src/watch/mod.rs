//! Dataspace watch informers — revision cursors, watch events, informer snapshots, and selector
//! authority bounds.
//!
//! Borrows the list/watch/informer idea from Kubernetes but stays in canonical
//! Preserves/capability/replay terms.

mod events;
mod informer;
mod model;

pub use events::validate_cursor_freshness;
pub use events::validate_selector_authority;
pub use events::validate_watch_events;
pub use informer::validate_informer_snapshot;
pub use model::FieldSelector;
pub use model::InformerSnapshot;
pub use model::InformerValidationInput;
pub use model::InformerValidationResult;
pub use model::LabelSelector;
pub use model::RevisionCursor;
pub use model::SelectorOperator;
pub use model::WatchEvent;
pub use model::WatchEventKind;
pub use model::WatchSelector;

pub const MAX_WATCH_EVENTS: usize = 4096;
pub const MAX_SELECTOR_LABELS: usize = 64;
pub const MAX_SELECTOR_FIELDS: usize = 16;
const _: () = assert!(MAX_WATCH_EVENTS > 0);
