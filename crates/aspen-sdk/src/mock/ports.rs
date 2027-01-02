//! Per-interface port implementations for [`super::InMemoryFabricHost`].
// r[impl molten.wasm_component.official_aspen_sdk]

fn check_table_capacity(current_len: usize, table: &str) -> Result<(), crate::fault::HostError> {
    if current_len >= super::MAX_IN_MEMORY_ENTRIES {
        return Err(crate::fault::HostError::new(
            crate::fault::HostErrorClass::BudgetExceeded,
            "capacity-exceeded",
            alloc::format!("{table} reached limit of {} entries", super::MAX_IN_MEMORY_ENTRIES),
        ));
    }
    Ok(())
}

impl crate::bridge::DataspacePort for super::InMemoryFabricHost {
    fn dataspace_assert_fact(&mut self, assertion: &[u8]) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        let content_ref = molten_preserves_core::identity::ContentRef::of_bytes(assertion).into_string();
        if !self.assertions.contains_key(&content_ref) {
            check_table_capacity(self.assertions.len(), "dataspace")?;
        }
        self.assertions.insert(content_ref.clone(), assertion.to_vec());
        Ok(content_ref)
    }

    fn dataspace_retract_fact(&mut self, assertion_ref: &str) -> Result<(), crate::fault::HostError> {
        self.begin_call()?;
        let _ = self.assertions.remove(assertion_ref);
        Ok(())
    }

    fn dataspace_query_facts(
        &mut self,
        pattern: &[u8],
        max_matches: u32,
    ) -> Result<alloc::vec::Vec<alloc::vec::Vec<u8>>, crate::fault::HostError> {
        self.begin_call()?;
        let max_matches_u32 = max_matches.min(crate::bridge::MAX_QUERY_MATCHES);
        let max_matches_count = usize::try_from(max_matches_u32).map_err(|_| {
            crate::fault::HostError::new(
                crate::fault::HostErrorClass::BudgetExceeded,
                "query-limit",
                "query match limit exceeds host pointer width",
            )
        })?;
        let mut results = alloc::vec::Vec::new();
        for payload in self.assertions.values() {
            if results.len() >= max_matches_count {
                break;
            }
            if pattern.is_empty()
                || payload.as_slice() == pattern
                || payload.windows(pattern.len()).any(|window| window == pattern)
            {
                results.push(payload.clone());
            }
        }
        debug_assert!(results.len() <= max_matches_count);
        debug_assert!(results.len() <= self.assertions.len());
        Ok(results)
    }
}

impl crate::bridge::ActorPort for super::InMemoryFabricHost {
    fn actor_send(&mut self, target: &str, message: &[u8]) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        if self.sent_messages.len() >= super::MAX_IN_MEMORY_EVENTS {
            return Err(crate::fault::HostError::new(
                crate::fault::HostErrorClass::BudgetExceeded,
                "message-log-full",
                "in-memory message buffer full",
            ));
        }
        let envelope_ref = molten_preserves_core::identity::ContentRef::of_bytes(message).into_string();
        self.sent_messages.push(super::RecordedMessage {
            target: alloc::string::String::from(target),
            payload: message.to_vec(),
            timeout_ms: None,
        });
        Ok(envelope_ref)
    }

    fn actor_call(
        &mut self,
        target: &str,
        message: &[u8],
        timeout_ms: u64,
    ) -> Result<alloc::vec::Vec<u8>, crate::fault::HostError> {
        self.begin_call()?;
        if timeout_ms == 0 {
            return Err(crate::fault::HostError::new(
                crate::fault::HostErrorClass::DeadlineExceeded,
                "zero-timeout",
                "actor.call timeout_ms must be positive",
            ));
        }
        if self.sent_messages.len() >= super::MAX_IN_MEMORY_EVENTS {
            return Err(crate::fault::HostError::new(
                crate::fault::HostErrorClass::BudgetExceeded,
                "message-log-full",
                "in-memory message buffer full",
            ));
        }
        self.sent_messages.push(super::RecordedMessage {
            target: alloc::string::String::from(target),
            payload: message.to_vec(),
            timeout_ms: Some(timeout_ms),
        });
        debug_assert!(timeout_ms > 0);
        debug_assert!(self.sent_messages.len() <= super::MAX_IN_MEMORY_EVENTS);
        Ok(self.canned_call_reply.clone().unwrap_or_else(|| message.to_vec()))
    }

    fn actor_self_id(&mut self) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.actor_id.clone())
    }
}

impl crate::bridge::StatePort for super::InMemoryFabricHost {
    fn state_get(&mut self, key: &str) -> Result<Option<alloc::vec::Vec<u8>>, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.kv_state.get(key).cloned())
    }

    fn state_put(&mut self, key: &str, value: &[u8]) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        if !self.kv_state.contains_key(key) {
            check_table_capacity(self.kv_state.len(), "state")?;
        }
        self.kv_state.insert(alloc::string::String::from(key), value.to_vec());
        self.compute_state_root()
    }

    fn state_delete(&mut self, key: &str) -> Result<bool, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.kv_state.remove(key).is_some())
    }

    fn state_checkpoint_root(&mut self) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        self.compute_state_root()
    }
}

impl crate::bridge::BlobPort for super::InMemoryFabricHost {
    fn blob_get(&mut self, object_ref: &str) -> Result<alloc::vec::Vec<u8>, crate::fault::HostError> {
        self.begin_call()?;
        self.blobs.get(object_ref).cloned().ok_or_else(|| {
            crate::fault::HostError::new(
                crate::fault::HostErrorClass::HostFault,
                "blob-not-found",
                "blob ref not found in store",
            )
        })
    }

    fn blob_put(&mut self, bytes: &[u8]) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        let object_ref = molten_preserves_core::identity::ContentRef::of_bytes(bytes).into_string();
        if !self.blobs.contains_key(&object_ref) {
            check_table_capacity(self.blobs.len(), "blob")?;
        }
        self.blobs.insert(object_ref.clone(), bytes.to_vec());
        Ok(object_ref)
    }

    fn blob_has(&mut self, object_ref: &str) -> Result<bool, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.blobs.contains_key(object_ref))
    }
}

impl crate::bridge::TimePort for super::InMemoryFabricHost {
    fn time_logical_now(&mut self) -> Result<u64, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.logical_now_ms)
    }

    fn time_schedule_timer(
        &mut self,
        delay_ms: u64,
        payload: &[u8],
    ) -> Result<alloc::string::String, crate::fault::HostError> {
        self.begin_call()?;
        let fire_at_ms = self.logical_now_ms.saturating_add(delay_ms);
        let mut seed = alloc::vec::Vec::with_capacity(8_usize.saturating_add(payload.len()));
        seed.extend_from_slice(&fire_at_ms.to_be_bytes());
        seed.extend_from_slice(payload);
        let timer_ref = molten_preserves_core::identity::domain_ref("aspen-sdk.timer.v1", &seed).into_string();
        if !self.timers.contains_key(&timer_ref) {
            check_table_capacity(self.timers.len(), "timers")?;
        }
        self.timers.insert(timer_ref.clone(), (fire_at_ms, payload.to_vec()));
        Ok(timer_ref)
    }

    fn time_cancel_timer(&mut self, timer_ref: &str) -> Result<bool, crate::fault::HostError> {
        self.begin_call()?;
        Ok(self.timers.remove(timer_ref).is_some())
    }
}

impl crate::bridge::TelemetryPort for super::InMemoryFabricHost {
    fn telemetry_emit(&mut self, event_name: &str, attributes: &[u8]) -> Result<(), crate::fault::HostError> {
        self.begin_call()?;
        if self.telemetry_events.len() >= super::MAX_IN_MEMORY_EVENTS {
            return Err(crate::fault::HostError::new(
                crate::fault::HostErrorClass::BudgetExceeded,
                "telemetry-log-full",
                "in-memory telemetry buffer full",
            ));
        }
        self.telemetry_events.push(super::RecordedTelemetry {
            event_name: alloc::string::String::from(event_name),
            attributes: attributes.to_vec(),
        });
        Ok(())
    }
}

impl crate::bridge::FabricHost for super::InMemoryFabricHost {
    fn fence(&self) -> crate::fault::ExecutionFence {
        self.fence
    }
}
