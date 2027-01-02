pub(super) fn run(command: super::command::Top) -> molten::failures::Result<()> {
    match command {
        super::command::Top::RunFixture { out } => {
            let run = molten::engine::run_vat_fixture()?;
            write_fixture(&out, &run.value, &run.run_ref, FixtureLabel("vat fixture run"))
        }
        super::command::Top::SnapshotFixture { out } => {
            let snapshot = molten::engine::run_vat_snapshot_fixture()?;
            write_fixture(&out, &snapshot.value, &snapshot.fixture_ref, FixtureLabel("vat snapshot fixture"))
        }
        super::command::Top::RestoreFixture { out } => {
            let restore = molten::engine::run_vat_restore_fixture()?;
            write_fixture(&out, &restore.value, &restore.fixture_ref, FixtureLabel("vat restore fixture"))
        }
        super::command::Top::PromiseFixture { out } => {
            let promise = molten::engine::run_vat_promise_fixture()?;
            write_fixture(&out, &promise.value, &promise.fixture_ref, FixtureLabel("vat promise fixture"))
        }
        super::command::Top::AmbientAuthorityFixture { out } => {
            let authority = molten::engine::run_vat_ambient_authority_fixture()?;
            write_fixture(&out, &authority.value, &authority.fixture_ref, FixtureLabel("vat ambient authority fixture"))
        }
        super::command::Top::RightsFixture { out } => {
            let rights = molten::engine::run_vat_rights_fixture()?;
            write_fixture(&out, &rights.value, &rights.fixture_ref, FixtureLabel("vat rights fixture"))
        }
        super::command::Top::DistributedRefFixture { out } => {
            let distributed_ref = molten::engine::run_vat_distributed_ref_fixture()?;
            write_fixture(
                &out,
                &distributed_ref.value,
                &distributed_ref.fixture_ref,
                FixtureLabel("vat distributed ref fixture"),
            )
        }
        super::command::Top::TimeTravelFixture { out } => {
            let debug = molten::engine::run_vat_time_travel_fixture()?;
            write_fixture(&out, &debug.value, &debug.fixture_ref, FixtureLabel("vat time travel fixture"))
        }
        super::command::Top::ReplayFixture { out } => {
            let replay = molten::engine::run_vat_replay_fixture()?;
            write_fixture(&out, &replay.value, &replay.fixture_ref, FixtureLabel("vat replay fixture"))
        }
        super::command::Top::AuthorityGraphFixture { out } => {
            let graph = molten::engine::run_vat_authority_graph_fixture()?;
            write_fixture(&out, &graph.value, &graph.fixture_ref, FixtureLabel("vat authority graph fixture"))
        }
        super::command::Top::PortableStorageFixture { out } => {
            let storage = molten::engine::run_vat_portable_storage_fixture()?;
            write_fixture(&out, &storage.value, &storage.fixture_ref, FixtureLabel("vat portable storage fixture"))
        }
        super::command::Top::Show { report } => {
            let value = crate::app::shared::io::read_preserves_file(&report)?;
            println!("{}", molten::engine::vat_fixture_summary(&value)?);
            Ok(())
        }
    }
}

struct FixtureLabel<'a>(&'a str);

fn write_fixture(
    out: &std::path::Path,
    value: &preserves::IOValue,
    reference: &str,
    label: FixtureLabel<'_>,
) -> molten::failures::Result<()> {
    crate::app::shared::io::write_file(out, &molten::codec::to_text(value)?)?;
    println!("{}: {reference}", label.0);
    Ok(())
}
