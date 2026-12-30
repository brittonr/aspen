//! Deterministic 9-repo × 6-column Rising-Tide fleet capability matrix model and projection.

#[path = "matrix/cells.rs"]
mod cells;
#[path = "matrix/project.rs"]
mod compute;
#[path = "matrix/model.rs"]
mod model;

pub use compute::project_fleet_capability_matrix;
pub use compute::project_fleet_capability_matrix_with_trusted_keys;
pub use model::FleetCapabilityMatrix;
pub use model::MatrixCell;
pub use model::MatrixCellState;
pub use model::MatrixColumn;
pub use model::RepoCapabilityRow;
