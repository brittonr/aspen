use super::WorldPromotionReceiptPort;

const RECEIPT_DIRECTORY: &str = "world-promotion/receipts";
const MAX_RECEIPT_BYTES: u64 = 1 << 20;

/// Content-addressed receipt storage under the node storage namespace.
pub struct LocalPromotionReceipts {
    storage: molten_node_host::node_state::Scope,
}

impl LocalPromotionReceipts {
    pub fn open(state_root: &std::path::Path) -> molten_node_host::error::Result<Self> {
        let root = molten_node_host::node_state::DirectoryRoot::open(state_root)?;
        let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
        Ok(Self { storage })
    }
}

impl WorldPromotionReceiptPort for LocalPromotionReceipts {
    fn publish_promotion_receipt(
        &mut self,
        receipt: &super::CanonicalWorldPromotionRecord,
    ) -> molten_node_host::error::Result<()> {
        let hash = blake3::hash(&receipt.bytes).to_hex().to_string();
        let path = molten_node_host::node_state::RelativePath::parse(&format!("{RECEIPT_DIRECTORY}/{hash}.preserves"))?;
        if self.storage.try_exists(&path)? {
            let existing = self.storage.read(&path, MAX_RECEIPT_BYTES)?;
            return if existing == receipt.bytes {
                Ok(())
            } else {
                Err(molten_node_host::error::Failure::invalid_harness(
                    "stored promotion receipt does not match its content address",
                ))
            };
        }
        self.storage
            .create_dir_all(&molten_node_host::node_state::RelativePath::parse(RECEIPT_DIRECTORY)?)?;
        self.storage.write(&path, &receipt.bytes)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn receipt(bytes: &[u8]) -> super::super::CanonicalWorldPromotionRecord {
        super::super::CanonicalWorldPromotionRecord {
            record_ref: "blake3:0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            value: preserves::IOValue::new(0),
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn receipts_are_content_addressed_idempotent_and_tamper_evident() {
        let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
        let root = molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone root"));
        root.create_layout().expect("state layout");
        let mut receipts = LocalPromotionReceipts {
            storage: root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage"),
        };
        let record = receipt(b"canonical promotion receipt");
        receipts.publish_promotion_receipt(&record).expect("first publication");
        receipts.publish_promotion_receipt(&record).expect("idempotent publication");
        let hash = blake3::hash(&record.bytes).to_hex().to_string();
        let path = molten_node_host::node_state::RelativePath::parse(&format!("{RECEIPT_DIRECTORY}/{hash}.preserves"))
            .expect("receipt path");
        receipts.storage.write(&path, b"tampered").expect("tamper");
        assert!(receipts.publish_promotion_receipt(&record).is_err());
    }
}
