use super::super::*;

pub(in super::super) fn validate_gate_chain_verify_receipt(
    value: &IoValue,
    link: &crate::lineage::ChainLink,
    range_predicate_ref: &str,
    predicate_receipt_refs: &[String],
) -> Result<()> {
    let receipt = value
        .collect_simple_record("chain-verify-receipt-v1", Some(11))
        .ok_or_else(|| Failure::invalid_harness("gate chain evidence missing chain verify receipt"))?;
    let schema = required_string(&receipt[0], "chain verify receipt schema")?;
    if schema != EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA {
        return Err(Failure::invalid_harness(format!(
            "unsupported chain verify receipt schema {schema}; expected {EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA}"
        )));
    }
    let decision = required_record_string(&receipt[1], "decision", crate::codec::FieldLabel("chain verify decision"))?;
    if decision != "pass" {
        return Err(Failure::invalid_harness(format!(
            "gate chain verify receipt decision must be pass, got {decision}"
        )));
    }
    let anchor_ref =
        required_record_optional_hash(&receipt[3], "anchor", crate::codec::FieldLabel("chain verify anchor"))?
            .ok_or_else(|| Failure::invalid_harness("gate chain verify receipt missing anchor"))?;
    let expected_head = required_record_optional_hash(
        &receipt[4],
        "expected-head",
        crate::codec::FieldLabel("chain verify expected head"),
    )?
    .ok_or_else(|| Failure::invalid_harness("gate chain verify receipt missing expected head"))?;
    if anchor_ref != link.link_ref || expected_head != link.link_ref {
        return Err(Failure::invalid_harness("gate chain verify receipt does not bind the anchored head"));
    }
    let discovered_heads = required_record_hash_sequence(&receipt[5], "discovered-heads")?;
    let verified_links = required_record_hash_sequence(&receipt[6], "verified-links")?;
    let payload_refs = required_record_hash_sequence(&receipt[7], "payloads")?;
    let predicate_refs = required_record_hash_sequence(&receipt[8], "predicates")?;
    if discovered_heads != vec![link.link_ref.clone()] || verified_links != vec![link.link_ref.clone()] {
        return Err(Failure::invalid_harness("gate chain verify receipt must cover exactly the anchored report link"));
    }
    if payload_refs != vec![link.payload.artifact_ref.clone()] {
        return Err(Failure::invalid_harness("gate chain verify receipt payload refs do not bind the report payload"));
    }
    if predicate_refs != predicate_receipt_refs {
        return Err(Failure::invalid_harness(
            "gate chain verify receipt predicate refs do not match embedded predicate receipts",
        ));
    }
    if !predicate_refs.iter().any(|predicate_ref| predicate_ref == range_predicate_ref) {
        return Err(Failure::invalid_harness("gate chain verify receipt does not bind checkpoint range predicate"));
    }
    debug_assert_eq!(anchor_ref, link.link_ref);
    debug_assert_eq!(predicate_refs.len(), predicate_receipt_refs.len());
    Ok(())
}

#[derive(Clone, Copy)]
pub(in super::super) struct PredicateExpectation<'a> {
    pub(in super::super) expected_ref: &'a str,
    pub(in super::super) expected_kind: &'a str,
}

pub(in super::super) fn require_chain_predicate<'a>(
    predicates: &'a [crate::lineage::ChainPredicateReceipt],
    expected: PredicateExpectation<'_>,
) -> Result<&'a crate::lineage::ChainPredicateReceipt> {
    let predicate = predicates
        .iter()
        .find(|predicate| predicate.receipt_ref == expected.expected_ref)
        .ok_or_else(|| Failure::invalid_harness("gate chain evidence missing checkpoint range predicate"))?;
    if predicate.predicate != expected.expected_kind || predicate.decision != "pass" {
        return Err(Failure::invalid_harness(format!(
            "gate chain predicate {} must be a passing {} receipt",
            expected.expected_ref, expected.expected_kind
        )));
    }
    Ok(predicate)
}

pub(in super::super) fn require_chain_predicate_kind(
    predicates: &[crate::lineage::ChainPredicateReceipt],
    expected_kind: &str,
) -> Result<()> {
    if predicates
        .iter()
        .any(|predicate| predicate.predicate == expected_kind && predicate.decision == "pass")
    {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "gate chain evidence missing passing {expected_kind} predicate receipt"
        )))
    }
}

#[derive(Debug, Clone)]
pub(in super::super) struct TurnJournalBuilder {
    pub(in super::super) actor_id: String,
    pub(in super::super) chain: crate::lineage::ChainScope,
    pub(in super::super) links: Vec<crate::lineage::ChainLink>,
    pub(in super::super) link_values: Vec<IoValue>,
    pub(in super::super) payload_refs: Vec<String>,
}

pub(in super::super) struct LinkEnds<'a> {
    pub(in super::super) anchor_ref: &'a String,
    pub(in super::super) head_ref: &'a String,
}

pub(in super::super) fn build_turn_journals(
    report: &super::super::super::schema::Report,
) -> Result<TurnJournalEvidence> {
    let suite = super::super::super::schema::parse_suite(&report.suite_value)?;
    if suite.steps.len() != report.observations.len() {
        return Err(Failure::invalid_harness("turn journal evidence requires one observation per suite step"));
    }
    let mut builders: OrderedMap<String, TurnJournalBuilder> = OrderedMap::new();
    for (position, observation) in report.observations.iter().enumerate() {
        append_turn_journal_observation(&mut builders, report, observation, &suite.steps[position])?;
    }

    let mut journals = Vec::with_capacity(builders.len());
    for builder in builders.into_values() {
        journals.push(build_turn_journal_chain(builder, report)?);
    }
    let mut evidence = TurnJournalEvidence {
        aggregate_ref: String::new(),
        journals,
    };
    evidence.aggregate_ref = canonical_hash(&turn_journals_value(&evidence))?;
    debug_assert_eq!(suite.steps.len(), report.observations.len());
    debug_assert!(!evidence.aggregate_ref.is_empty());
    Ok(evidence)
}

pub(in super::super) fn append_turn_journal_observation(
    builders: &mut OrderedMap<String, TurnJournalBuilder>,
    report: &super::super::super::schema::Report,
    observation: &super::super::super::schema::Observation,
    step: &super::super::super::core::CoreStep,
) -> Result<()> {
    let actor_id = step.primary_actor().to_string();
    let computed_step_ref = canonical_hash(&super::super::super::schema::step_value(step)?)?;
    if observation.step_ref != computed_step_ref {
        return Err(Failure::invalid_harness(format!(
            "turn journal observation {} step ref does not match embedded suite step",
            observation.index
        )));
    }
    let builder = builders.entry(actor_id.clone()).or_insert_with(|| TurnJournalBuilder {
        actor_id: actor_id.clone(),
        chain: crate::lineage::ChainScope::new("harness-turn-journal", actor_id.clone(), report.report_ref.clone()),
        links: Vec::new(),
        link_values: Vec::new(),
        payload_refs: Vec::new(),
    });
    let observation_ref = observation.observation_ref.clone();
    let payload =
        crate::lineage::ChainPayload::new("turn-observation", observation_ref.clone(), HARNESS_OBSERVATION_SCHEMA);
    let context_refs = turn_journal_context_refs(report, observation, &actor_id)?;
    let trellis_input_ref = turn_journal_trellis_input_ref(observation, &actor_id)?;
    let producer = turn_journal_producer()?;
    let input = if let Some(previous) = builder.links.last() {
        crate::lineage::ChainLinkInput::append(previous, payload, context_refs, producer, trellis_input_ref)
    } else {
        crate::lineage::ChainLinkInput::genesis(
            builder.chain.clone(),
            payload,
            context_refs,
            producer,
            trellis_input_ref,
        )
    };
    let link_value = crate::lineage::chain_link_value(&input)?;
    let link = crate::lineage::parse_chain_link(&link_value)?;
    builder.payload_refs.push(observation_ref);
    builder.link_values.push(link_value);
    builder.links.push(link);
    debug_assert_eq!(builder.links.len(), builder.link_values.len());
    debug_assert_eq!(builder.links.len(), builder.payload_refs.len());
    Ok(())
}

pub(in super::super) fn turn_journal_trellis_input_ref(
    observation: &super::super::super::schema::Observation,
    actor_id: &str,
) -> Result<String> {
    canonical_hash(&record("turn-journal-input", vec![
        string(actor_id),
        u64_value(observation.index),
        record("observation", vec![string(&observation.observation_ref)]),
        string(&observation.step_ref),
        string(&observation.before_state_hash),
        string(&observation.after_state_hash),
        record("event-refs", vec![sequence(observation.event_refs.iter().map(string).collect())]),
    ]))
}

pub(in super::super) fn build_turn_journal_chain(
    builder: TurnJournalBuilder,
    report: &super::super::super::schema::Report,
) -> Result<TurnJournalChainEvidence> {
    let link_refs = builder.links.iter().map(|link| link.link_ref.clone()).collect::<Vec<_>>();
    let ends = link_ends(&link_refs)?;
    let context_refs = actor_refs(report, &builder.actor_id)?;
    let predicate_values = predicate_values(&link_refs, &builder.payload_refs, &context_refs, &ends)?;
    let predicate_receipt_refs = predicate_refs(&predicate_values)?;
    let verify_receipt_value =
        verify_value(&builder.chain, &link_refs, &builder.payload_refs, &ends, &predicate_receipt_refs)?;
    let verify_receipt_ref = canonical_hash(&verify_receipt_value)?;
    debug_assert_eq!(link_refs.len(), builder.payload_refs.len());
    debug_assert!(!verify_receipt_ref.is_empty());
    Ok(TurnJournalChainEvidence {
        actor_id: builder.actor_id,
        link_refs,
        payload_refs: builder.payload_refs,
        verify_receipt_ref,
        predicate_receipt_refs,
        link_values: builder.link_values,
        verify_receipt_value,
        predicate_values,
    })
}

pub(in super::super) fn link_ends(link_refs: &[String]) -> Result<LinkEnds<'_>> {
    let Some(anchor_ref) = link_refs.first() else {
        return Err(Failure::invalid_harness("turn journal chain must contain at least one link"));
    };
    let Some(head_ref) = link_refs.last() else {
        return Err(Failure::invalid_harness("turn journal chain must contain a head link"));
    };
    Ok(LinkEnds { anchor_ref, head_ref })
}

pub(in super::super) fn actor_refs(
    report: &super::super::super::schema::Report,
    actor_id: &str,
) -> Result<Vec<String>> {
    Ok(vec![
        report.report_ref.clone(),
        report.suite_ref.clone(),
        canonical_hash(&record("turn-journal-actor", vec![string(actor_id)]))?,
    ])
}

pub(in super::super) fn predicate_values(
    link_refs: &[String],
    payload_refs: &[String],
    context_refs: &[String],
    ends: &LinkEnds<'_>,
) -> Result<Vec<IoValue>> {
    Ok(vec![
        crate::lineage::chain_predicate_receipt_value(&crate::lineage::ChainPredicateReceiptValueInput {
            predicate: crate::lineage::SEGMENT_NO_GAP_PREDICATE,
            decision: "pass",
            subject_refs: link_refs,
            input_refs: payload_refs,
            context_refs,
            checks: &[
                crate::lineage::ChainCheck::pass("segment-contiguity"),
                crate::lineage::ChainCheck::pass("canonical-link-order"),
            ],
        })?,
        crate::lineage::chain_predicate_receipt_value(&crate::lineage::ChainPredicateReceiptValueInput {
            predicate: crate::lineage::SEGMENT_NO_FORK_PREDICATE,
            decision: "pass",
            subject_refs: std::slice::from_ref(ends.head_ref),
            input_refs: link_refs,
            context_refs,
            checks: &[
                crate::lineage::ChainCheck::pass("fork-policy-profile"),
                crate::lineage::ChainCheck::pass("fork-evidence-binding"),
            ],
        })?,
        crate::lineage::chain_predicate_receipt_value(&crate::lineage::ChainPredicateReceiptValueInput {
            predicate: crate::lineage::DESCENDS_FROM_ANCHOR_PREDICATE,
            decision: "pass",
            subject_refs: &[ends.anchor_ref.clone(), ends.head_ref.clone()],
            input_refs: link_refs,
            context_refs,
            checks: &[
                crate::lineage::ChainCheck::pass("anchor-descent"),
                crate::lineage::ChainCheck::pass("head-binding"),
            ],
        })?,
    ])
}

pub(in super::super) fn predicate_refs(values: &[IoValue]) -> Result<Vec<String>> {
    Ok(values
        .iter()
        .map(crate::lineage::parse_chain_predicate_receipt)
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .map(|receipt| receipt.receipt_ref)
        .collect())
}
