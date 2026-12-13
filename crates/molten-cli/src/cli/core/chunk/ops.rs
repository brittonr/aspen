mod metadata;
mod object;

type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: super::Top) -> Outcome<()> {
    match command {
        super::Top::Put { .. } => object::put(command),
        super::Top::Verify { .. } => object::verify(command),
        super::Top::Read { .. } => object::read(command),
        super::Top::Range { .. } => object::range(command),
        super::Top::Sync { .. } => object::sync(command),
        super::Top::IrohPublish { .. } => object::iroh_publish(command),
        super::Top::IrohFetch { .. } => object::iroh_fetch(command),
        super::Top::Pin { .. } => metadata::pin(command),
        super::Top::Unpin { .. } => metadata::unpin(command),
        super::Top::PinChunk { .. } => metadata::pin_one(command),
        super::Top::UnpinChunk { .. } => metadata::unpin_one(command),
        super::Top::IndexStatus { .. } => metadata::index_status(command),
        super::Top::IndexRebuild { .. } => metadata::index_rebuild(command),
        super::Top::ReceiptList { .. } => metadata::receipt_list(command),
        super::Top::ReceiptShow { .. } => metadata::receipt_show(command),
        super::Top::Lineage { .. } => metadata::lineage(command),
        super::Top::Gc { .. } => object::gc(command),
    }
}

fn wrong_handler(name: &'static str) -> Outcome<()> {
    Err(molten::failures::Failure::invalid_harness(format!(
        "chunk {name} handler received a mismatched command"
    )))
}
