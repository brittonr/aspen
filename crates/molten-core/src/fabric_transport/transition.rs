use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod emit;
mod lookup;
mod lossy;
mod opening;
mod registry;
mod teardown;
mod traffic;

use emit::*;

const NO_AUTOMATIC_RETRIES: u64 = 0;
const EVENT_SLOT: u64 = 1;
const FIRST_SEQUENCE: u64 = 0;

/// Borrowed inputs that every command handler shares.
#[derive(Clone, Copy)]
struct Step<'a> {
    profile: &'a TransportProfile,
    state: &'a TransportState,
    operation_id: &'a str,
}

/// The session and stream handles that a stream-scoped command addresses.
#[derive(Clone, Copy)]
struct StreamHandle<'a> {
    session_id: &'a ScopedTransportId,
    stream_id: &'a ScopedTransportId,
}

/// A content-addressed payload with its declared size.
#[derive(Clone, Copy)]
struct Payload<'a> {
    payload_ref: &'a str,
    payload_bytes: u64,
}

// r[impl molten.fabric_transport.port_contract]
// r[impl molten.fabric_transport.protocol_registration]
// r[impl molten.fabric_transport.session_streams]
// r[impl molten.fabric_transport.flow_control]
// r[impl molten.fabric_transport.identity_separation]
// r[impl molten.fabric_transport.failure_semantics]
pub fn apply_transport_command(
    profile: &TransportProfile,
    state: &TransportState,
    command: &TransportCommand,
) -> Result<TransportTransition, Vec<TransportIssue>> {
    let mut issues = validate_transport_profile(profile).err().unwrap_or_default();
    validate_operation_id(command.operation_id(), &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    let step = Step {
        profile,
        state,
        operation_id: command.operation_id(),
    };
    dispatch_setup(step, command)
}

// The three dispatchers form a ring. Each destructures its own commands and
// hands every other command to the next one, so each is total on its own and
// a command reaches its handler after at most two hand-offs.

/// Registration, drain, cleanup, and session or stream opening.
fn dispatch_setup(step: Step<'_>, command: &TransportCommand) -> Result<TransportTransition, Vec<TransportIssue>> {
    match command {
        TransportCommand::Register { descriptor, .. } => registry::register_protocol(step, descriptor),
        TransportCommand::TransferOwnership {
            descriptor,
            prior_generation,
            cleanup_evidence_ref,
            ..
        } => registry::transfer_protocol(step, descriptor, *prior_generation, cleanup_evidence_ref),
        TransportCommand::BeginDrain {
            alpn,
            service_id,
            generation,
            ..
        } => registry::begin_drain(step, registry::ListenerTarget {
            alpn,
            service_id,
            generation: *generation,
        }),
        TransportCommand::CleanupListener {
            alpn,
            service_id,
            generation,
            cleanup_evidence_ref,
            ..
        } => registry::cleanup_listener(
            step,
            registry::ListenerTarget {
                alpn,
                service_id,
                generation: *generation,
            },
            cleanup_evidence_ref,
        ),
        TransportCommand::OpenSession {
            session_id,
            alpn,
            direction,
            peer,
            observed_tick,
            deadline_tick,
            ..
        } => opening::open_session(step, opening::NewSession {
            session_id,
            alpn,
            direction: *direction,
            peer,
            observed_tick: *observed_tick,
            deadline_tick: *deadline_tick,
        }),
        TransportCommand::OpenStream {
            session_id,
            stream_id,
            direction,
            initial_credit_bytes,
            ..
        } => opening::open_stream(step, StreamHandle { session_id, stream_id }, *direction, *initial_credit_bytes),
        TransportCommand::SendFrame { .. }
        | TransportCommand::ReceiveFrame { .. }
        | TransportCommand::AcknowledgeFrame { .. }
        | TransportCommand::SendDatagram { .. }
        | TransportCommand::CompleteDatagram { .. }
        | TransportCommand::GrantCredit { .. }
        | TransportCommand::HalfCloseStream { .. }
        | TransportCommand::CloseStream { .. }
        | TransportCommand::CloseSession { .. }
        | TransportCommand::Cancel { .. }
        | TransportCommand::FailSession { .. } => dispatch_flow(step, command),
    }
}

/// Frame submission, receipt, and acknowledgement, and datagram submission.
fn dispatch_flow(step: Step<'_>, command: &TransportCommand) -> Result<TransportTransition, Vec<TransportIssue>> {
    match command {
        TransportCommand::SendFrame {
            session_id,
            stream_id,
            payload_ref,
            payload_bytes,
            observed_tick,
            ..
        } => {
            let payload = Payload {
                payload_ref,
                payload_bytes: *payload_bytes,
            };
            traffic::send_frame(step, StreamHandle { session_id, stream_id }, payload, *observed_tick)
        }
        TransportCommand::ReceiveFrame {
            session_id,
            stream_id,
            payload_ref,
            payload_bytes,
            sequence,
            observed_tick,
            ..
        } => {
            let payload = Payload {
                payload_ref,
                payload_bytes: *payload_bytes,
            };
            traffic::receive_frame(step, StreamHandle { session_id, stream_id }, payload, traffic::FrameTiming {
                sequence: *sequence,
                observed_tick: *observed_tick,
            })
        }
        TransportCommand::AcknowledgeFrame {
            session_id,
            stream_id,
            payload_bytes,
            ..
        } => traffic::acknowledge_frame(step, StreamHandle { session_id, stream_id }, *payload_bytes),
        TransportCommand::SendDatagram {
            session_id,
            payload_ref,
            payload_bytes,
            observed_tick,
            ..
        } => {
            let payload = Payload {
                payload_ref,
                payload_bytes: *payload_bytes,
            };
            lossy::send_datagram(step, session_id, payload, *observed_tick)
        }
        TransportCommand::Register { .. }
        | TransportCommand::TransferOwnership { .. }
        | TransportCommand::BeginDrain { .. }
        | TransportCommand::CleanupListener { .. }
        | TransportCommand::OpenSession { .. }
        | TransportCommand::OpenStream { .. }
        | TransportCommand::CompleteDatagram { .. }
        | TransportCommand::GrantCredit { .. }
        | TransportCommand::HalfCloseStream { .. }
        | TransportCommand::CloseStream { .. }
        | TransportCommand::CloseSession { .. }
        | TransportCommand::Cancel { .. }
        | TransportCommand::FailSession { .. } => dispatch_settle(step, command),
    }
}

/// Datagram completion, credit grants, half-close, close, cancellation, and failure.
fn dispatch_settle(step: Step<'_>, command: &TransportCommand) -> Result<TransportTransition, Vec<TransportIssue>> {
    match command {
        TransportCommand::CompleteDatagram {
            session_id,
            payload_bytes,
            delivered,
            ..
        } => lossy::complete_datagram(step, session_id, *payload_bytes, *delivered),
        TransportCommand::GrantCredit {
            session_id,
            stream_id,
            credit_bytes,
            ..
        } => traffic::grant_credit(step, StreamHandle { session_id, stream_id }, *credit_bytes),
        TransportCommand::HalfCloseStream {
            session_id,
            stream_id,
            send_direction,
            ..
        } => teardown::half_close_stream(step, StreamHandle { session_id, stream_id }, *send_direction),
        TransportCommand::CloseStream {
            session_id, stream_id, ..
        } => teardown::close_stream(step, StreamHandle { session_id, stream_id }),
        TransportCommand::CloseSession { session_id, .. } => teardown::close_session(step, session_id),
        TransportCommand::Cancel { target, .. } => teardown::cancel(step, target),
        TransportCommand::FailSession {
            session_id,
            class,
            delivery_definitive,
            ..
        } => teardown::fail_session(step, session_id, *class, *delivery_definitive),
        TransportCommand::Register { .. }
        | TransportCommand::TransferOwnership { .. }
        | TransportCommand::BeginDrain { .. }
        | TransportCommand::CleanupListener { .. }
        | TransportCommand::OpenSession { .. }
        | TransportCommand::OpenStream { .. }
        | TransportCommand::SendFrame { .. }
        | TransportCommand::ReceiveFrame { .. }
        | TransportCommand::AcknowledgeFrame { .. }
        | TransportCommand::SendDatagram { .. } => dispatch_setup(step, command),
    }
}

fn count(value: usize) -> Result<u64, Vec<TransportIssue>> {
    u64::try_from(value).map_err(|_| vec![TransportIssue::CounterOverflow])
}

fn increment(value: u64) -> Result<u64, Vec<TransportIssue>> {
    value.checked_add(1).ok_or_else(|| vec![TransportIssue::CounterOverflow])
}

struct ByteAdd {
    current: u64,
    added: u64,
}

fn checked_add(add: ByteAdd) -> Result<u64, Vec<TransportIssue>> {
    add.current.checked_add(add.added).ok_or_else(|| vec![TransportIssue::CounterOverflow])
}
