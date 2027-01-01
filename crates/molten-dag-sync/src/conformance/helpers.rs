use molten_core::dag_sync::*;
use molten_fabric_transport::*;

use super::*;

pub(super) fn scoped_id(opaque_ref: &str) -> ScopedTransportId {
    ScopedTransportId {
        opaque_ref: opaque_ref.to_string(),
        service_id: DAG_TRANSPORT_SERVICE.to_string(),
        generation: DAG_TRANSPORT_GENERATION,
    }
}

pub(super) fn send_command(
    session_id: &ScopedTransportId,
    stream_id: &ScopedTransportId,
    request: &GraphFetchRequest,
    payload: &[u8],
) -> molten_node_host::error::Result<TransportCommand> {
    let payload_bytes = u64::try_from(payload.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("DAG transport payload length exceeds u64"))?;
    Ok(TransportCommand::SendFrame {
        operation_id: DAG_TRANSPORT_OPERATION_REF.to_string(),
        session_id: session_id.clone(),
        stream_id: stream_id.clone(),
        payload_ref: format!("blake3:{}", blake3::hash(payload).to_hex()),
        payload_bytes,
        observed_tick: observed_tick(request.sequence)?,
    })
}

pub(super) fn observed_tick(sequence: usize) -> molten_node_host::error::Result<u64> {
    let sequence = u64::try_from(sequence)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("DAG request sequence exceeds u64"))?;
    Ok(DAG_TRANSPORT_INITIAL_TICK.saturating_add(sequence))
}

pub(super) fn dag_request_payload(request: &GraphFetchRequest) -> Vec<u8> {
    format!(
        "{}:{}:{}:{}",
        request.object_ref.kind(),
        request.object_ref.as_str(),
        request.assigned_peer.as_ref().map_or("unassigned", GraphPeerId::as_str),
        request.sequence
    )
    .into_bytes()
}
