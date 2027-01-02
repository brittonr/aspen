//! The coordination stop handshake: `stop` publishes its request without rewriting a file a reader
//! holds, torn reads are no request, a complete request is honored only by its own process
//! instance, and a request that stays unparseable is reported.

use std::io::Read as _;

const CORRUPT: &[u8] = b"{\"schema\":";

struct Fixture {
    workspace: crate::test_support::ProcessWorkspace,
    root: crate::node_state::DirectoryRoot,
    authorization: super::super::super::operator::access::Authorization,
    instance_ref: String,
}

#[derive(Clone, Copy)]
struct ActiveDoc<'a> {
    instance_ref: &'a str,
    state: &'a str,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let (workspace, root) = super::super::super::recipe::cohorttests::provisioned_member(label);
        let authorization =
            super::super::super::operator::access::Authorization::load(&root).expect("provisioned authority");
        let instance_ref = super::instance_ref(&authorization.grant).expect("process instance");
        Self {
            workspace,
            root,
            authorization,
            instance_ref,
        }
    }

    /// A control document for `doc.instance_ref` under the current grant.
    fn document(&self, doc: ActiveDoc<'_>) -> Vec<u8> {
        serde_json::to_vec(&super::Active {
            schema: "molten.coordination-active.v1".into(),
            instance_ref: doc.instance_ref.into(),
            grant_ref: self.authorization.grant.grant_ref().into(),
            node_id: self.authorization.grant.node_id().into(),
            endpoint: self.authorization.grant.endpoint().into(),
            state: doc.state.into(),
        })
        .expect("control document")
    }

    /// The complete stop request `control::stop` publishes for `instance_ref`.
    fn request(&self, instance_ref: &str) -> Vec<u8> {
        self.document(ActiveDoc {
            instance_ref,
            state: "stop-requested",
        })
    }

    /// A request for another process instance under the same grant.
    fn other_request(&self) -> Vec<u8> {
        self.request(&super::instance_ref(&self.authorization.grant).expect("other process instance"))
    }

    fn publish(&self, name: &str, bytes: &[u8]) {
        self.root.publish(&super::path(name).expect("control path"), bytes).expect("published document");
    }

    /// Leaves `bytes` at the stop request in place, as a non-atomic writer does mid-replacement.
    fn leave(&self, bytes: &[u8]) {
        self.root.write(&super::path(super::STOP).expect("stop path"), bytes).expect("stop request bytes");
    }

    fn poll(&self, stop: &mut super::StopPoll) -> crate::failures::Result<bool> {
        stop.requested(&self.authorization, &self.instance_ref)
    }

    /// Leaves a corrupt request and polls it once less than the bound, each poll clean.
    fn corrupt_within_bound(&self, stop: &mut super::StopPoll) {
        self.leave(CORRUPT);
        for _ in 1..super::MAX_UNREADABLE_STOP_POLLS {
            assert!(!self.poll(stop).expect("within the bound"));
        }
    }
}

// r[verify molten.consensus.coordination_stop_publication]
#[test]
fn stop_publishes_its_request_without_rewriting_a_file_a_reader_holds() {
    let fixture = Fixture::new("control-stop-publish");
    fixture.publish(
        super::ACTIVE,
        &fixture.document(ActiveDoc {
            instance_ref: &fixture.instance_ref,
            state: "running",
        }),
    );
    let previous = fixture.other_request();
    fixture.publish(super::STOP, &previous);
    let held_path = AsRef::<std::path::Path>::as_ref(&fixture.workspace).join(super::STOP);
    let mut held = std::fs::File::open(held_path).expect("a reader holds the previous request");
    let mut poll = super::StopPoll::default();
    let stopped = std::thread::scope(|scope| {
        let stopping = scope.spawn(|| super::stop(&fixture.authorization));
        while !fixture.poll(&mut poll).expect("host poll") {
            assert!(!stopping.is_finished(), "stop ended before its request reached the host");
            std::thread::yield_now();
        }
        fixture.publish(
            super::ACTIVE,
            &fixture.document(ActiveDoc {
                instance_ref: &fixture.instance_ref,
                state: "stopped",
            }),
        );
        stopping.join().expect("stop thread")
    })
    .expect("stop observes the host stopped");
    assert_eq!(stopped["stopped"], true, "{stopped}");
    let mut observed = Vec::new();
    held.read_to_end(&mut observed).expect("held read");
    assert_eq!(observed, previous, "stop never rewrote the file the reader holds");
}

// r[verify molten.consensus.coordination_stop_publication]
#[test]
fn a_torn_stop_request_is_no_request_until_the_complete_one_is_honored() {
    let fixture = Fixture::new("control-stop-torn");
    let mut stop = super::StopPoll::default();
    assert!(!fixture.poll(&mut stop).expect("no request yet"));
    let complete = fixture.request(&fixture.instance_ref);
    // The states a reader saw on molten-vm-a1-1: truncated to nothing, then partly written.
    for torn in [&complete[..0], &complete[..complete.len() / 2]] {
        fixture.leave(torn);
        assert!(!fixture.poll(&mut stop).expect("a torn request is not a host error"));
    }
    fixture.leave(&complete);
    assert!(fixture.poll(&mut stop).expect("complete request"), "the complete request stops this instance");
}

// r[verify molten.consensus.coordination_stop_publication]
#[test]
fn a_published_request_for_another_instance_is_ignored() {
    let fixture = Fixture::new("control-stop-other");
    let other = super::instance_ref(&fixture.authorization.grant).expect("earlier process instance");
    fixture
        .root
        .publish(&super::path(super::STOP).expect("stop path"), &fixture.request(&other))
        .expect("published stop request");
    let mut stop = super::StopPoll::default();
    assert!(!fixture.poll(&mut stop).expect("another instance's request"), "only its own instance stops");
}

// r[verify molten.consensus.coordination_stop_publication]
#[test]
fn a_request_that_stays_unparseable_is_reported_after_the_bound() {
    let fixture = Fixture::new("control-stop-corrupt");
    let mut stop = super::StopPoll::default();
    fixture.corrupt_within_bound(&mut stop);
    // Only consecutive unparseable polls count: an absent request starts the bound again,
    fixture
        .root
        .remove_regular_file(&super::path(super::STOP).expect("stop path"))
        .expect("request removed");
    assert!(!fixture.poll(&mut stop).expect("absent request"));
    fixture.corrupt_within_bound(&mut stop);
    // and so does a parseable request, even one for another instance.
    fixture.publish(super::STOP, &fixture.other_request());
    assert!(!fixture.poll(&mut stop).expect("another instance's request"));
    fixture.corrupt_within_bound(&mut stop);
    let reported = fixture.poll(&mut stop).expect_err("a request unparseable past the bound is reported");
    assert!(reported.to_string().contains("unparseable for 10 consecutive polls"), "{reported}");
}
