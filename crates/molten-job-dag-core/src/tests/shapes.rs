//! Graph parsing and admission, topological planning, requests, and analyses.
//!
//! The case files are mounted under names their test names do not repeat.
// r[verify molten.job_dag.no_std_job_dag_kernel]

#[path = "shapes/requests.rs"]
mod intake;
#[path = "shapes/analyses.rs"]
mod previews;
#[path = "shapes/plans.rs"]
mod scheduling;
mod support;
#[path = "shapes/graphs.rs"]
mod topology;
