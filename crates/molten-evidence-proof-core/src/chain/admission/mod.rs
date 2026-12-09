//! Admission of links, anchors and checkpoints, and the shape and transition rules they pass.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod admit;
pub mod append;
pub mod coverage;
pub mod rules;
pub mod succession;
pub mod verdicts;

use super::*;
