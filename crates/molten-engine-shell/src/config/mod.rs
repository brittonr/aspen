const MAX_RUNTIME_ACTORS: usize = 1024;
const MAX_RUNTIME_SUBSCRIPTIONS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuntimeStartupConfig {
    pub source_language: RuntimeConfigSource,
    #[serde(default = "default_cluster_consensus_config")]
    pub consensus: molten_runtime_policy_shell::quorum::ClusterConsensusConfig,
    pub actors: Vec<RuntimeActorConfig>,
    pub subscriptions: Vec<RuntimeSubscriptionConfig>,
}

fn default_cluster_consensus_config() -> molten_runtime_policy_shell::quorum::ClusterConsensusConfig {
    molten_runtime_policy_shell::quorum::ClusterConsensusConfig {
        algorithm_profile: molten_runtime_policy_shell::quorum::CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: Some(molten_runtime_policy_shell::quorum::CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: None,
        required_evidence_refs: Vec::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeConfigSource {
    Nickel,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuntimeActorConfig {
    pub id: super::ActorId,
    pub kind: RuntimeActorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeActorKind {
    Native,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuntimeSubscriptionConfig {
    pub actor: super::ActorId,
    pub subject_preserves: String,
}

impl RuntimeStartupConfig {
    // r[impl molten.nickel_toolchain.boundary]
    pub fn from_nickel_export_json(source: &str) -> molten_node_host::error::Result<Self> {
        let config: Self = serde_json::from_str(source).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid Nickel runtime export JSON: {error}"))
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        if self.source_language != RuntimeConfigSource::Nickel {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "runtime startup config must come from Nickel export",
            ));
        }
        molten_runtime_policy_shell::quorum::validate_cluster_consensus_config(&self.consensus)?;
        if self.actors.len() > MAX_RUNTIME_ACTORS {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "runtime startup config exceeds {MAX_RUNTIME_ACTORS} actors"
            )));
        }
        if self.subscriptions.len() > MAX_RUNTIME_SUBSCRIPTIONS {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "runtime startup config exceeds {MAX_RUNTIME_SUBSCRIPTIONS} subscriptions"
            )));
        }
        for subscription in &self.subscriptions {
            super::runtime_value(&molten_preserves_shell::parse_text(&subscription.subject_preserves)?)?;
            if !self.actors.iter().any(|actor| actor.id == subscription.actor) {
                return Err(molten_node_host::error::Failure::invalid_harness(format!(
                    "subscription actor {} is not declared",
                    subscription.actor.as_str()
                )));
            }
        }
        debug_assert_eq!(self.source_language, RuntimeConfigSource::Nickel);
        debug_assert!(self.actors.len() <= MAX_RUNTIME_ACTORS);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    const TEST_CONTENT_REF: &str = "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn nickel_export_loads_typed_actor_and_subscription_config() {
        let source = r#"{
            "source_language": "nickel",
            "actors": [{ "id": "actor:consumer", "kind": "native" }],
            "subscriptions": [{ "actor": "actor:consumer", "subject_preserves": "\"service.ready\"" }]
        }"#;
        let config = super::RuntimeStartupConfig::from_nickel_export_json(source).expect("config");
        assert_eq!(config.source_language, super::RuntimeConfigSource::Nickel);
        assert_eq!(config.consensus.algorithm_profile, molten_runtime_policy_shell::quorum::CONSENSUS_PROFILE_RAFT);
        assert_eq!(config.actors[0].kind, super::RuntimeActorKind::Native);
        assert_eq!(config.actors[0].id.as_str(), "actor:consumer");
        assert_eq!(config.subscriptions[0].subject_preserves, "\"service.ready\"");
    }

    #[test]
    fn nickel_export_loads_explicit_consensus_profile_config() {
        let source = format!(
            r#"{{
            "source_language": "nickel",
            "consensus": {{
                "algorithm_profile": "raft",
                "profile_version": "raft-production-v1",
                "placement_ref": "{TEST_CONTENT_REF}",
                "required_evidence_refs": ["{TEST_CONTENT_REF}"]
            }},
            "actors": [{{ "id": "actor:consumer", "kind": "native" }}],
            "subscriptions": []
        }}"#
        );
        let config = super::RuntimeStartupConfig::from_nickel_export_json(&source).expect("config");
        assert_eq!(config.consensus.algorithm_profile, molten_runtime_policy_shell::quorum::CONSENSUS_PROFILE_RAFT);
        assert_eq!(config.consensus.profile_version.as_deref(), Some("raft-production-v1"));
        assert_eq!(config.consensus.placement_ref.as_deref(), Some(TEST_CONTENT_REF));
    }

    #[test]
    fn nickel_export_rejects_unknown_consensus_profile_config() {
        let source = r#"{
            "source_language": "nickel",
            "consensus": { "algorithm_profile": "raftt" },
            "actors": [],
            "subscriptions": []
        }"#;
        let error = super::RuntimeStartupConfig::from_nickel_export_json(source).expect_err("bad consensus");
        assert!(error.to_string().contains("unsupported consensus algorithm profile raftt"));
    }

    // r[verify molten.nickel_toolchain.boundary]
    #[test]
    fn nickel_export_rejects_subscription_for_undeclared_actor() {
        let source = r#"{
            "source_language": "nickel",
            "actors": [],
            "subscriptions": [{ "actor": "actor:missing", "subject_preserves": "\"service.ready\"" }]
        }"#;
        let error = super::RuntimeStartupConfig::from_nickel_export_json(source).expect_err("missing actor");
        assert!(error.to_string().contains("subscription actor actor:missing is not declared"));
    }
}
