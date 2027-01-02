pub struct Authority<'a> {
    pub proofset: &'a crate::capabilities_core::GrantProofset,
    pub head: &'a str,
}
impl crate::dag_sync::DagAuthorityPort for Authority<'_> {
    fn observe_authority(
        &mut self,
        plan: &molten_core::dag_sync::GraphPullPlan,
    ) -> crate::failures::Result<crate::dag_sync::AuthorityObservation> {
        if plan.missing.iter().any(|object| object.as_str() != self.head) {
            return Err(super::super::invalid("DAG authority refuses objects outside exact local grant"));
        }
        let proof = self.proofset;
        let admitted = crate::capabilities_core::admit_capability(proof, &crate::capabilities_core::GrantRequest {
            holder_ref: proof.holder_ref.clone(),
            session_ref: proof.session_ref.clone(),
            context_ref: proof.context_ref.clone(),
            resource_ref: self.head.to_string(),
            ability: "federation:import".to_string(),
            scope: "local-registry".to_string(),
            at_tick: super::transport::NOW,
            required_policy_refs: proof.policy_refs.clone(),
            required_resource_refs: proof.resource_refs.clone(),
            required_token_kind: None,
            caveat_context: Vec::new(),
        })?;
        if admitted.decision != "pass" {
            return Err(super::super::invalid("DAG local capability denied"));
        }
        debug_assert_eq!(admitted.decision, "pass");
        debug_assert!(!admitted.receipt_ref.is_empty());
        Ok(crate::dag_sync::AuthorityObservation {
            authority_ref: admitted.receipt_ref,
            plan_ref: plan.plan_ref.clone(),
            epoch_ref: plan.epoch_ref.clone(),
            generation: plan.generation,
            admitted: true,
        })
    }
}
pub struct Resources<'a> {
    pub scope: &'a crate::node_state::Scope,
    pub remaining: usize,
}
impl crate::dag_sync::DagResourcePort for Resources<'_> {
    fn reserve(
        &mut self,
        plan: &molten_core::dag_sync::GraphPullPlan,
    ) -> crate::failures::Result<crate::dag_sync::ResourceObservation> {
        self.remaining = self
            .remaining
            .checked_sub(plan.missing.len())
            .ok_or_else(|| super::super::invalid("DAG object reservation exhausted"))?;
        let value = crate::codec::record("federation-live-resource-reservation-v1", vec![
            crate::codec::string(plan.plan_ref.as_str()),
            crate::codec::u64_value(
                u64::try_from(plan.missing.len()).map_err(|_| super::super::invalid("reservation overflow"))?,
            ),
            crate::codec::u64_value(super::transport::LIMIT),
        ]);
        let reservation_ref = persist(self.scope, "reservation.preserves", &value)?;
        Ok(crate::dag_sync::ResourceObservation {
            reservation_ref,
            plan_ref: plan.plan_ref.clone(),
            admitted: true,
        })
    }
    /// The reservation stays admitted only while the persisted reservation leaf still hashes to it.
    fn confirm(
        &mut self,
        plan: &molten_core::dag_sync::GraphPullPlan,
        reservation_ref: &str,
    ) -> crate::failures::Result<crate::dag_sync::ResourceObservation> {
        let leaf = crate::node_state::RelativePath::parse("reservation.preserves")?;
        let is_held = if self.scope.try_exists(&leaf)? {
            let bytes = self.scope.read(&leaf, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
            crate::codec::content_ref_from_bytes(&bytes) == reservation_ref
        } else {
            false
        };
        Ok(crate::dag_sync::ResourceObservation {
            reservation_ref: reservation_ref.to_string(),
            plan_ref: plan.plan_ref.clone(),
            admitted: is_held,
        })
    }
}
pub struct Progress<'a> {
    pub scope: &'a crate::node_state::Scope,
}
impl crate::dag_sync::DagProgressPort for Progress<'_> {
    fn load(
        &mut self,
        _epoch: &molten_core::dag_sync::DagEpochRef,
    ) -> crate::failures::Result<Option<molten_core::dag_sync::GraphPullProgress>> {
        if self.scope.try_exists(&crate::node_state::RelativePath::parse("dag-progress.preserves")?)? {
            return Err(super::super::invalid(
                "live fixture requires a fresh receiver; retained progress cannot be overwritten",
            ));
        }
        Ok(None)
    }
    fn store(&mut self, progress: &molten_core::dag_sync::GraphPullProgress) -> crate::failures::Result<String> {
        persist(self.scope, "dag-progress.preserves", &crate::dag_sync::canonical_graph_progress(progress)?.value)
    }
}
pub struct Observations<'a> {
    pub scope: &'a crate::node_state::Scope,
}
fn publish_entry(
    scope: &crate::node_state::Scope,
    leaf: &str,
    entry: &crate::dag_sync::CanonicalGraphEntry,
) -> crate::failures::Result<()> {
    persist(scope, leaf, &entry.value)?;
    Ok(())
}
impl crate::dag_sync::DagObservationPort for Observations<'_> {
    fn publish_response(&mut self, response: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        publish_entry(self.scope, "dag-response.preserves", response)
    }
    fn publish_progress(&mut self, progress: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        publish_entry(self.scope, "dag-observation.preserves", progress)
    }
}
pub struct Receipts<'a> {
    pub scope: &'a crate::node_state::Scope,
}
impl crate::dag_sync::DagReceiptPort for Receipts<'_> {
    fn publish_receipt(&mut self, receipt: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        publish_entry(self.scope, "dag-receipt.preserves", receipt)
    }
}
pub fn persist(
    scope: &crate::node_state::Scope,
    leaf: &str,
    value: &preserves::IOValue,
) -> crate::failures::Result<String> {
    scope.write(&crate::node_state::RelativePath::parse(leaf)?, &crate::codec::canonical_bytes(value)?)?;
    crate::codec::canonical_hash(value)
}
pub struct RequestSpec<'a> {
    pub head: &'a str,
    pub session: &'a str,
    pub schema: &'a str,
    pub encoded_bytes: u64,
}

pub fn request(
    spec: RequestSpec<'_>,
) -> crate::failures::Result<(molten_core::dag_sync::PullGraph, molten_core::dag_sync::GraphPullRequest)> {
    let RequestSpec {
        head,
        session,
        schema,
        encoded_bytes,
    } = spec;
    let node = molten_core::dag_sync::DagNodeRef::new(head).map_err(|_| super::super::invalid("invalid node ref"))?;
    let schema =
        molten_core::dag_sync::DagSchemaRef::new(schema).map_err(|_| super::super::invalid("invalid schema ref"))?;
    let root = molten_core::dag_sync::DagRootRef::new(super::transport::reference("federation-live-root"))
        .map_err(|_| super::super::invalid("invalid root ref"))?;
    let graph = molten_core::dag_sync::PullGraph {
        roots: vec![molten_core::dag_sync::GraphRoot {
            root_ref: root.clone(),
            domain: "federation-live".to_string(),
            node_ref: node.clone(),
            schema_ref: schema.clone(),
        }],
        nodes: vec![molten_core::dag_sync::GraphNode {
            node_ref: node,
            schema_ref: schema,
            payload_ref: None,
            encoded_bytes,
            edges: Vec::new(),
        }],
    };
    let request = molten_core::dag_sync::GraphPullRequest {
        root_refs: vec![root],
        strategy: molten_core::dag_sync::GraphPullStrategy::PeerPartitioned,
        inventory: molten_core::dag_sync::GraphInventory { available: Vec::new() },
        progress: None,
        peers: vec![
            molten_core::dag_sync::GraphPeerId::new("federation-live-provider")
                .map_err(|_| super::super::invalid("invalid DAG peer"))?,
        ],
        epoch_ref: molten_core::dag_sync::DagEpochRef::new(session)
            .map_err(|_| super::super::invalid("invalid session ref"))?,
        generation: 1,
        policy_ref: molten_core::dag_sync::DagPolicyRef::new(super::transport::reference("federation-live-dag-policy"))
            .map_err(|_| super::super::invalid("invalid DAG policy"))?,
        bounds: molten_core::dag_sync::GraphBounds {
            max_nodes: 1,
            max_edges: 1,
            max_roots: 1,
            max_depth: 1,
            max_bytes: super::transport::LIMIT,
            max_steps: 8,
            max_peers: 1,
        },
    };
    debug_assert_eq!(graph.roots.len(), 1);
    debug_assert_eq!(request.root_refs.len(), 1);
    Ok((graph, request))
}
