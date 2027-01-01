mod artifactauth;
mod concurrency;
#[path = "tests/production.rs"]
mod keygen;
#[path = "tests/status.rs"]
mod readback;
mod receipts;
#[path = "tests/revocation.rs"]
mod scoped;

use self::keygen::*;
use self::receipts::*;
use super::*;

pub(super) fn resolve_key(
    adapter: &IrohEd25519<'_>,
    purpose: KeyPurpose,
    policy_label: &str,
    first_boot: FirstBootKeyGeneration,
) -> molten_node_host::error::Result<ResolvedProductionKey> {
    adapter.resolve_or_generate(purpose, &test_ref(policy_label), first_boot)
}
