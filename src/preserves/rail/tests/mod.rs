use super::*;

#[path = "../../parts/rail/tests/m000/p001/body.rs"]
mod boundary;
#[path = "../../parts/rail/tests/m000/p000/body.rs"]
mod core;
mod embedded;
#[path = "../../parts/rail/tests/m000/p002/body.rs"]
mod toolkit;

use self::core::*;
