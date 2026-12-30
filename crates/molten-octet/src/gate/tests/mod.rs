use super::*;

#[path = "corpus.rs"]
mod archive;
mod denials;
#[path = "strict_profile.rs"]
mod hardening;
#[path = "self_referential_pubkey.rs"]
mod trustlint;
#[path = "baseline.rs"]
mod waivers;

use self::hardening::*;
use self::waivers::*;
