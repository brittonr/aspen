/// Refusal reasons emitted by [`super::DeliveryFenceGuard`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DeliveryFenceError {
    EmptyField(&'static str),
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    StaleFence {
        queue_id: String,
        item_ref: String,
        high_water: super::DeliveryFenceToken,
        presented: super::DeliveryFenceToken,
    },
    ClaimHeld {
        queue_id: String,
        item_ref: String,
        holder: String,
        lease_until_tick: u64,
    },
    ClaimNotFound {
        queue_id: String,
        item_ref: String,
    },
    LeaseExpired {
        queue_id: String,
        item_ref: String,
        lease_until_tick: u64,
        now_tick: u64,
    },
    ConsumerMismatch {
        expected: String,
        presented: String,
    },
}

impl std::fmt::Display for DeliveryFenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "delivery fence field `{field}` must not be empty"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical tick {presented_tick} regressed below {current_tick}"),
            Self::StaleFence {
                queue_id,
                item_ref,
                high_water,
                presented,
            } => write!(
                formatter,
                "stale delivery fence for `{queue_id}/{item_ref}`: presented {presented:?}, high-water {high_water:?}"
            ),
            Self::ClaimHeld {
                queue_id,
                item_ref,
                holder,
                lease_until_tick,
            } => write!(
                formatter,
                "delivery item `{queue_id}/{item_ref}` is held by `{holder}` until tick {lease_until_tick}"
            ),
            Self::ClaimNotFound { queue_id, item_ref } => {
                write!(formatter, "no active delivery claim for `{queue_id}/{item_ref}`")
            }
            Self::LeaseExpired {
                queue_id,
                item_ref,
                lease_until_tick,
                now_tick,
            } => write!(
                formatter,
                "delivery claim `{queue_id}/{item_ref}` expired at tick {lease_until_tick} (now={now_tick})"
            ),
            Self::ConsumerMismatch { expected, presented } => {
                write!(formatter, "delivery consumer mismatch: expected `{expected}`, got `{presented}`")
            }
        }
    }
}

impl std::error::Error for DeliveryFenceError {}
