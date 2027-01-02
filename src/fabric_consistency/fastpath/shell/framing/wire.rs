//! The fast-path wire message family. It rides its own Iroh ALPN beside the base Raft protocol and
//! never adds a variant to the base engine's `Message`, so a group without an admitted acceleration
//! never sees one of these frames. Every frame names the base term (the acceleration view maps onto
//! the Raft term), the fencing epoch, and the configuration epoch it was sent under; receivers drop
//! frames of any other term or epoch.

type Value = preserves::Value<preserves::IOValue>;
type Operation = molten_fastpath_core::quorate::OperationIdentity;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;
type Ack = molten_fastpath_core::acceleration::accept::PositionedAcknowledgement;
type Report = molten_fastpath_core::acceleration::recover::RecoveryReport;

pub const FAST_PATH_FRAME_SCHEMA: &str = "molten.consensus.fastpath-frame.v1";

const FRAME_ARITY: usize = 8;
const ACCEPT_ARITY: usize = 2;
const ACKNOWLEDGE_ARITY: usize = 6;
const REPORT_ARITY: usize = 4;
const INSTALL_ARITY: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FastPathMessage {
    /// The leader's fan-out of one accepted command, in its acceptance order.
    Accept {
        operation: Box<Operation>,
        command: Command,
    },
    /// A replica's durable acknowledgement of one command at one position behind one prefix.
    Acknowledge(Box<Ack>),
    /// The leader of a new term asks every replica for its recovery report.
    RequestReports,
    /// A paused replica's whole acceptance order of its last normal view, with the command each
    /// position accepted, so a new leader can propose a recovered command it never received.
    Report { report: Report, commands: Vec<Command> },
    /// The leader resumed `view` after its recovery marker committed.
    Install { view: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathFrame {
    pub group_binding_ref: String,
    pub from: String,
    pub to: String,
    pub term: u64,
    pub fencing_epoch: u64,
    pub config_epoch: u64,
    pub message: FastPathMessage,
}

fn ack_value(ack: &Ack) -> crate::failures::Result<preserves::IOValue> {
    let acknowledgement = &ack.acknowledgement;
    Ok(crate::codec::record("acknowledge", vec![
        crate::codec::string(&acknowledgement.replica_id),
        crate::codec::u64_value(acknowledgement.acceleration_view),
        crate::codec::u64_value(acknowledgement.base_view),
        super::codec::operation_value(&acknowledgement.operation),
        super::codec::position_value(ack.position)?,
        super::codec::operations_value(&ack.prefix),
    ]))
}

fn ack_of(fields: &[Value]) -> crate::failures::Result<FastPathMessage> {
    Ok(FastPathMessage::Acknowledge(Box::new(Ack {
        acknowledgement: molten_fastpath_core::quorate::FastAcknowledgement {
            replica_id: super::codec::string_of(&fields[0], "acknowledging replica")?,
            acceleration_view: super::codec::count_of(&fields[1], "acknowledged acceleration view")?,
            base_view: super::codec::count_of(&fields[2], "acknowledged base view")?,
            operation: super::codec::operation_of(&fields[3])?,
        },
        position: super::codec::position_of(&fields[4], "acknowledged position")?,
        prefix: super::codec::operations_of(&fields[5], "acknowledged prefix")?,
    })))
}

fn message_value(message: &FastPathMessage) -> crate::failures::Result<preserves::IOValue> {
    Ok(match message {
        FastPathMessage::Accept { operation, command } => crate::codec::record("accept", vec![
            super::codec::operation_value(operation),
            super::codec::command_value(command),
        ]),
        FastPathMessage::Acknowledge(ack) => ack_value(ack)?,
        FastPathMessage::RequestReports => crate::codec::record("request-reports", Vec::new()),
        FastPathMessage::Report { report, commands } => crate::codec::record("report", vec![
            crate::codec::string(&report.replica_id),
            crate::codec::u64_value(report.base_view),
            super::codec::operations_value(&report.accepted),
            crate::codec::sequence(commands.iter().map(super::codec::command_value).collect()),
        ]),
        FastPathMessage::Install { view } => crate::codec::record("install", vec![crate::codec::u64_value(*view)]),
    })
}

fn message_of(value: &Value) -> crate::failures::Result<FastPathMessage> {
    use preserves::ValueImpl;
    let message = if let Some(fields) = value.collect_simple_record("accept", Some(ACCEPT_ARITY)) {
        let fields: Vec<Value> = fields.iter().collect();
        FastPathMessage::Accept {
            operation: Box::new(super::codec::operation_of(&fields[0])?),
            command: super::codec::command_of(&fields[1])?,
        }
    } else if let Some(fields) = value.collect_simple_record("acknowledge", Some(ACKNOWLEDGE_ARITY)) {
        let fields: Vec<Value> = fields.iter().collect();
        ack_of(&fields)?
    } else if value.collect_simple_record("request-reports", Some(0)).is_some() {
        FastPathMessage::RequestReports
    } else if let Some(fields) = value.collect_simple_record("report", Some(REPORT_ARITY)) {
        let fields: Vec<Value> = fields.iter().collect();
        let commands = super::codec::items_of(&fields[3], "reported commands")?;
        FastPathMessage::Report {
            report: Report {
                replica_id: super::codec::string_of(&fields[0], "reporting replica")?,
                base_view: super::codec::count_of(&fields[1], "report base view")?,
                accepted: super::codec::operations_of(&fields[2], "reported acceptance order")?,
            },
            commands: commands
                .as_slice()
                .iter()
                .map(super::codec::command_of)
                .collect::<crate::failures::Result<_>>()?,
        }
    } else if let Some(fields) = value.collect_simple_record("install", Some(INSTALL_ARITY)) {
        let fields: Vec<Value> = fields.iter().collect();
        FastPathMessage::Install {
            view: super::codec::count_of(&fields[0], "installed view")?,
        }
    } else {
        return Err(crate::failures::Failure::invalid_harness("unsupported canonical fast-path message"));
    };
    debug_assert!(value.is_record());
    debug_assert!(ACCEPT_ARITY > 0);
    Ok(message)
}

/// The canonical bytes of a frame.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub fn encode_frame(frame: &FastPathFrame) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("fastpath-frame-v1", vec![
        crate::codec::string(FAST_PATH_FRAME_SCHEMA),
        crate::codec::string(&frame.group_binding_ref),
        crate::codec::string(&frame.from),
        crate::codec::string(&frame.to),
        crate::codec::u64_value(frame.term),
        crate::codec::u64_value(frame.fencing_epoch),
        crate::codec::u64_value(frame.config_epoch),
        message_value(&frame.message)?,
    ]))
}

/// Decode canonical frame bytes strictly.
pub fn decode_frame(bytes: &[u8]) -> crate::failures::Result<FastPathFrame> {
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = super::codec::fields(&decoded.value, "fastpath-frame-v1", FRAME_ARITY)?;
    if super::codec::string_of(&fields[0], "frame schema")? != FAST_PATH_FRAME_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("unsupported canonical fast-path frame schema"));
    }
    Ok(FastPathFrame {
        group_binding_ref: super::codec::string_of(&fields[1], "frame group binding")?,
        from: super::codec::string_of(&fields[2], "frame sender")?,
        to: super::codec::string_of(&fields[3], "frame recipient")?,
        term: super::codec::count_of(&fields[4], "frame term")?,
        fencing_epoch: super::codec::count_of(&fields[5], "frame fencing epoch")?,
        config_epoch: super::codec::count_of(&fields[6], "frame config epoch")?,
        message: message_of(&fields[7])?,
    })
}

/// The sender and content ref of frame bytes: what the fast-path listener binds to the
/// authenticated peer before it acknowledges the frame.
pub fn frame_sender(bytes: &[u8]) -> crate::failures::Result<(String, String)> {
    let frame = decode_frame(bytes)?;
    Ok((frame.from, crate::codec::content_ref_from_bytes(bytes)))
}
