use super::*;

#[path = "corpus.rs"]
mod archive;
mod denials;
#[path = "waivers/fixtures.rs"]
mod fixtures;
mod hardening;
mod trustlint;
#[path = "waivers/cases.rs"]
mod waivers;

use self::fixtures::*;
use self::hardening::*;
