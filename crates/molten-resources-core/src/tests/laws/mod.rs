//! Unit tests of the resource laws: records, admission, informers, placement, reconcile, and the
//! refusal text the shell keeps.

mod catalog;
mod controllers;
mod informers;
mod intake;
mod messages;
mod scheduling;

use super::support::*;
use crate::controllers::*;
use crate::informers::*;
use crate::intake::*;
use crate::records::*;
use crate::refusal::*;
use crate::scheduling::*;
