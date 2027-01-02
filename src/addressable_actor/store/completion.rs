use redb::ReadableDatabase;
use redb::ReadableTable;

use super::*;

pub(super) const COMPLETION_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("addressable_actor_completion_evidence_v1");

/// Existing actor-owner evidence only; no semantic state or authority is reconstructed here.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Evidence {
    pub ingress_ref: String,
    pub actor_key_ref: String,
    pub operation: EntityOperation,
    pub acknowledgement: molten_core::coordination_delivery::DispatchCall,
    pub receipt_bytes: Vec<u8>,
    pub receipt_ref: String,
}

impl Evidence {
    pub(crate) fn validate(&self) -> crate::failures::Result<()> {
        let decoded = crate::codec::strict_canonical_decode(&self.receipt_bytes)?;
        let fields = crate::codec::simple_record_fields(&decoded.value, ACTOR_COMMIT_RECEIPT_RECORD, 21)?;
        let text = |index: usize, label: &str| {
            crate::codec::record_string_field(&fields[index], crate::codec::RecordField {
                record: label,
                field: label,
            })
        };
        let request_ref = text(2, "request-ref")?;
        let EntityOperation::CompleteDelivery {
            delivery_item_ref,
            delivery_token_ref,
            ..
        } = &self.operation
        else {
            return Err(crate::failures::Failure::invalid_harness("retained actor evidence is not a completion"));
        };
        let molten_core::coordination_delivery::DispatchOperation::Acknowledge { token } =
            &self.acknowledgement.operation
        else {
            return Err(crate::failures::Failure::invalid_harness(
                "retained actor completion has no exact acknowledgement",
            ));
        };
        let effects_value = crate::codec::value_to_iovalue(&fields[12]);
        let effects = crate::codec::simple_record_fields(&effects_value, "effect-observations", 1)?;
        let observations = crate::codec::required_sequence_field(&effects[0], "completion effects")?;
        if observations.len() != 1 {
            return Err(crate::failures::Failure::invalid_harness(
                "retained actor completion has no single acknowledgement effect",
            ));
        }
        let effect_value = crate::codec::value_to_iovalue(&observations[0]);
        let effect = crate::codec::simple_record_fields(&effect_value, "effect-observation", 4)?;
        let disposition = crate::codec::required_string_field(&effect[2], "effect disposition")?;
        let outcome = crate::codec::optional_content_ref_string(&effect[3], "acknowledgement outcome")?;
        let inconsistent =
            || crate::failures::Failure::invalid_harness("retained actor completion evidence is inconsistent");
        let is_receipt_match = self.receipt_ref
            == crate::addressable_actor::records::commit_receipt_ref(&self.receipt_bytes)
            && text(0, "schema")? == ACTOR_COMMIT_RECEIPT_SCHEMA
            && text(1, "actor-key-ref")? == self.actor_key_ref;
        if !is_receipt_match {
            return Err(inconsistent());
        }
        let is_commit_match = text(3, "operation-ref")? == identify_entity_operation(&request_ref, &self.operation)
            && matches!(text(8, "status")?.as_str(), "applied" | "already-applied" | "applied-after-reconciliation")
            && text(9, "currentness")? == "linearizable";
        if !is_commit_match {
            return Err(inconsistent());
        }
        let is_effect_match = text(10, "durability")? == "durable" && disposition == "succeeded" && outcome.is_some();
        let is_token_refs_match = token.item_ref == *delivery_item_ref
            && token.token_ref == *delivery_token_ref
            && token.queue_id == self.acknowledgement.queue_id;
        let is_token_id_match = token.token_ref == molten_core::coordination_delivery::identify_dispatch_token(token);
        if !is_effect_match || !is_token_refs_match || !is_token_id_match {
            return Err(inconsistent());
        }
        debug_assert_eq!(token.item_ref, *delivery_item_ref);
        debug_assert_eq!(token.token_ref, *delivery_token_ref);
        Ok(())
    }

    pub(crate) fn matches_original(&self, original: Option<&molten_core::coordination_delivery::DispatchCall>) -> bool {
        original.is_none_or(|request| {
            molten_core::coordination_delivery::identify_dispatch_request(request)
                == molten_core::coordination_delivery::identify_dispatch_request(&self.acknowledgement)
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Key<'a> {
    pub(crate) actor_key_ref: &'a str,
    pub(crate) ingress_ref: &'a str,
}

impl Local {
    pub(crate) fn retain_completion(&mut self, evidence: &Evidence) -> PortResult<()> {
        evidence.validate().map_err(codec_error)?;
        let key = key(Key {
            actor_key_ref: &evidence.actor_key_ref,
            ingress_ref: &evidence.ingress_ref,
        });
        let bytes = serde_json::to_vec(evidence).map_err(codec_error)?;
        if bytes.len() > MAX_ACTOR_STATE_BYTES {
            return Err(port_error(
                ErrorCode("actor-completion-bound"),
                "actor completion evidence exceeds its byte bound",
            ));
        }
        let write = self.database().begin_write().map_err(redb_error)?;
        {
            let mut table = write.open_table(COMPLETION_TABLE).map_err(redb_error)?;
            if let Some(prior) = table.get(key.as_str()).map_err(redb_error)? {
                if prior.value() != bytes.as_slice() {
                    return Err(port_error(
                        ErrorCode("actor-completion-conflict"),
                        "original actor completion evidence cannot be replaced",
                    ));
                }
                return Ok(());
            }
            table.insert(key.as_str(), bytes.as_slice()).map_err(redb_error)?;
        }
        debug_assert!(bytes.len() <= MAX_ACTOR_STATE_BYTES);
        debug_assert!(!key.is_empty());
        write.commit().map_err(redb_error)
    }

    pub(crate) fn completion(&self, target: Key<'_>) -> PortResult<Option<Evidence>> {
        let read = self.database().begin_read().map_err(redb_error)?;
        let table = read.open_table(COMPLETION_TABLE).map_err(redb_error)?;
        let Some(bytes) = table.get(key(target).as_str()).map_err(redb_error)? else {
            return Ok(None);
        };
        if bytes.value().len() > MAX_ACTOR_STATE_BYTES {
            return Err(port_error(
                ErrorCode("actor-completion-bound"),
                "stored actor completion evidence exceeds its byte bound",
            ));
        }
        let evidence: Evidence = serde_json::from_slice(bytes.value()).map_err(codec_error)?;
        evidence.validate().map_err(codec_error)?;
        if evidence.actor_key_ref != target.actor_key_ref || evidence.ingress_ref != target.ingress_ref {
            return Err(port_error(
                ErrorCode("actor-completion-binding"),
                "stored actor completion evidence belongs to another request",
            ));
        }
        debug_assert_eq!(evidence.actor_key_ref, target.actor_key_ref);
        debug_assert_eq!(evidence.ingress_ref, target.ingress_ref);
        Ok(Some(evidence))
    }
}

fn key(target: Key<'_>) -> String {
    format!("{}/{}", target.actor_key_ref, target.ingress_ref)
}
