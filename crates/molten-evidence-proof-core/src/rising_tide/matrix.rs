//! Deterministic 9-repo × 6-column Rising-Tide fleet capability matrix model and projection.

mod cells;
mod model;
mod project;

pub use model::FleetCapabilityMatrix;
pub use model::MatrixCell;
pub use model::MatrixCellState;
pub use model::MatrixColumn;
pub use model::RepoCapabilityRow;
pub use project::project_fleet_capability_matrix;
pub use project::project_fleet_capability_matrix_with_trusted_keys;
