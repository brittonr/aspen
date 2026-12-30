mod fixtures;
mod helpers;
#[path = "distributed.rs"]
mod remote;
mod replay;
mod timetravel;
mod types;

pub use self::fixtures::run_vat_fixture;
pub use self::fixtures::run_vat_promise_fixture;
pub use self::fixtures::run_vat_snapshot_fixture;
use self::helpers::*;
pub use self::remote::run_vat_ambient_authority_fixture;
pub use self::remote::run_vat_distributed_ref_fixture;
pub use self::remote::run_vat_restore_fixture;
pub use self::remote::run_vat_rights_fixture;
pub use self::replay::run_vat_authority_graph_fixture;
pub use self::replay::run_vat_portable_storage_fixture;
pub use self::replay::run_vat_replay_fixture_with_generic_receipts;
pub use self::replay::vat_fixture_summary;
pub use self::timetravel::run_vat_time_travel_fixture;
pub use self::types::VatAmbientAuthorityFixture;
pub use self::types::VatCallEvidence;
pub use self::types::VatDebugFixture;
pub use self::types::VatDistributedRefFixture;
pub use self::types::VatFixtureRun;
pub use self::types::VatObjectRef;
pub use self::types::VatPromiseFixture;
pub use self::types::VatReferenceKind;
pub use self::types::VatReplayFixture;
pub use self::types::VatRestoreFixture;
pub use self::types::VatRightsFixture;
pub use self::types::VatSnapshotFixture;

type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

#[cfg(test)]
mod tests;
