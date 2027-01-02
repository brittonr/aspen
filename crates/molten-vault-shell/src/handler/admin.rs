//! Listing, machine revocation/restoration, audit log, and health handlers for
//! [`super::SecretAuthorityService`].

impl super::SecretAuthorityService {
    /// Handle `GET /v1/secrets/list` (and `GET /v1/secrets`). Never returns ciphertexts or
    /// plaintext.
    #[must_use]
    pub fn handle_list(&self) -> crate::AuthorityResponse {
        match self.store.list_metadata() {
            Ok((secrets, revoked_machines, rv)) => crate::AuthorityResponse::ok(serde_json::json!({
                "rv": rv,
                "secrets": secrets,
                "revoked_machines": revoked_machines,
            })),
            Err(err) => crate::AuthorityResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `POST /v1/secrets/revoke-machine`.
    #[must_use]
    pub fn handle_revoke_machine(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::AuthorityResponse {
        let parsed: super::payload::RevokeMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::AuthorityResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/revoke-machine body: {err}"),
                );
            }
        };
        let reason = parsed.reason.as_deref().unwrap_or("operator revoked");
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        debug_assert!(!effective_actor.is_empty());
        debug_assert!(!reason.is_empty());
        match self.store.revoke_machine(molten_vault_core::RevokeMachineInput {
            machine: &parsed.machine,
            actor: effective_actor,
            reason,
            now_ms,
        }) {
            Ok(record) => crate::AuthorityResponse::ok(serde_json::json!({
                "machine": record.machine,
                "revoked": true,
                "actor": record.actor,
                "reason": record.reason,
                "revoked_ms": record.revoked_ms,
            })),
            Err(err) => crate::AuthorityResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/restore-machine`.
    #[must_use]
    pub fn handle_restore_machine(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::AuthorityResponse {
        let parsed: super::payload::RestoreMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::AuthorityResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/restore-machine body: {err}"),
                );
            }
        };
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        debug_assert!(!effective_actor.is_empty());
        debug_assert!(actor.is_none() || effective_actor == actor.unwrap_or_default());
        match self.store.restore_machine(molten_vault_core::RestoreMachineInput {
            machine: &parsed.machine,
            actor: effective_actor,
            now_ms,
        }) {
            Ok(was_revoked) => crate::AuthorityResponse::ok(serde_json::json!({
                "machine": parsed.machine,
                "restored": true,
                "was_revoked": was_revoked,
            })),
            Err(err) => crate::AuthorityResponse::from_secret_error(&err),
        }
    }

    /// Handle `GET /v1/secrets/audit[?limit=<N>]`.
    #[must_use]
    pub fn handle_audit(&self, query: Option<&str>) -> crate::AuthorityResponse {
        let max_events = match super::payload::parse_audit_limit(query) {
            Ok(max_events) => max_events,
            Err(resp) => return resp,
        };
        match self.store.audit_log(max_events) {
            Ok(events) => {
                let total = events.len();
                crate::AuthorityResponse::ok(serde_json::json!({
                    "events": events,
                    "total": total,
                }))
            }
            Err(err) => crate::AuthorityResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `GET /v1/secrets/health`.
    #[must_use]
    pub fn handle_health(&self) -> crate::AuthorityResponse {
        match self.store.health_summary() {
            Ok(summary) => crate::AuthorityResponse::ok(serde_json::json!({
                "status": "ok",
                "authority": "aspen-vault",
                "secret_count": summary.secret_count,
                "revoked_machine_count": summary.revoked_machine_count,
                "audit_count": summary.audit_count,
                "rv": summary.rv,
                "uki_attestation_required": self.uki_policy.require_uki_attestation,
                "uki_policy_machine_count": self.uki_policy.machines.len(),
            })),
            Err(err) => crate::AuthorityResponse::error(500, "secret_store", err),
        }
    }
}
