use molten_core::content_store_adapter::*;

use super::CachedClient;
use super::EventInput;
use super::UNACKNOWLEDGED_PUT;
use super::bind_event;
use super::event;
use super::failure_from_issues;
use super::partial_state;
use crate::content_store_adapter::Artifact;
use crate::content_store_adapter::VerifiedChunkPayload;
use crate::content_store_adapter::manifest_descriptor;

mod object {
    use super::*;

    mod fetch;
    mod put;
    mod retention;

    pub use self::fetch::FetchInput;
    pub use self::fetch::ObjectExecution;
    pub use self::fetch::ObjectPublication;
    pub use self::fetch::fetch_object_chunks;
    use self::fetch::next_sequence;
    pub use self::fetch::publish_object_chunks;
    use self::fetch::terminate;
    use self::fetch::transition_error;
    pub use self::put::*;
    pub use self::retention::Retention;
    pub use self::retention::delete_chunk;
    pub(super) use self::retention::object_ref_from_key;

    #[cfg(test)]
    mod tests;

    #[cfg(test)]
    mod fault_tests;
}

#[cfg(test)]
use self::object::object_ref_from_key;
pub use self::object::*;

#[cfg(test)]
#[path = "object/contracts.rs"]
mod completion_tests;

#[cfg(test)]
fn live_reference(label: &str) -> String {
    crate::codec::content_ref_from_bytes(label.as_bytes())
}

#[cfg(test)]
fn live_profile() -> ContentAdapterProfile {
    crate::content_store_adapter::profile(
        "object",
        live_reference("profile"),
        ContentAdapterClass::ObjectStorage,
        ContentResourceBounds {
            max_total_bytes: 4096,
            max_chunk_count: 8,
            max_chunk_bytes: 4096,
            max_range_bytes: 4096,
            max_concurrent_operations: 1,
            max_queued_bytes: 4096,
            max_memory_bytes: 4096,
            max_deadline_ticks: 10,
            max_retries: 0,
            max_events: 16,
            max_status_entries: 8,
        },
        vec![live_reference("evidence")],
    )
    .expect("profile")
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::content_store_adapter::ClientConfig;
    use crate::content_store_adapter::LocalTier;

    #[tokio::test]
    #[ignore = "requires MOLTEN_S3_ENDPOINT and MOLTEN_S3_BUCKET"]
    async fn live_publish_and_fetch_run_the_transition_core() {
        let endpoint = std::env::var("MOLTEN_S3_ENDPOINT").expect("endpoint");
        let bucket = std::env::var("MOLTEN_S3_BUCKET").expect("bucket");
        let chunk_dir = tempfile::tempdir().expect("chunk root");
        let chunk_root = crate::blocks::CapabilityChunkRoot::open(chunk_dir.path()).expect("chunk root");
        let object = crate::blocks::put_bytes_with_root(&chunk_root, "artifact", b"live-object", 4).expect("put");
        let tier_dir = tempfile::tempdir().expect("tier");
        let tier = LocalTier::open(tier_dir.path(), 4096, false).expect("tier");
        let mut client = CachedClient::connect(
            ClientConfig {
                endpoint,
                region: "us-east-1".to_string(),
                bucket,
                access_key: "molten".to_string(),
                secret_key: "molten".to_string(),
                session_token: None,
            },
            tier,
        )
        .expect("client");
        let profile = live_profile();
        let publication = publish_object_chunks(&profile, &chunk_root, &object.manifest_ref, &mut client, "objects")
            .await
            .expect("publish");
        for key in &publication.keys {
            client.evict_local(&object_ref_from_key(key).expect("object ref")).expect("force remote fetch");
        }
        let command = crate::content_store_adapter::command(&profile, crate::content_store_adapter::CommandInput {
            operation_ref: live_reference("operation"),
            operation: ContentOperation::Get,
            manifest: &publication.manifest,
            range: None,
            submitted_tick: 0,
            deadline_tick: 10,
            retry_count: 0,
            cancelled: false,
            policy_refs: vec![live_reference("policy")],
        })
        .expect("command");
        let execution = fetch_object_chunks(
            FetchInput {
                profile: &profile,
                publication: &publication,
                command: &command,
                generation: 1,
                retained: None,
            },
            &mut client,
        )
        .await
        .expect("fetch");
        assert_eq!(execution.state.artifact.terminal, ContentTerminal::Verified);
        assert_eq!(execution.verified_chunks.len(), object.chunk_refs.len());
    }
}

#[cfg(test)]
mod live_fault_tests {
    use super::*;
    use crate::content_store_adapter::ClientConfig;
    use crate::content_store_adapter::LocalTier;

    #[tokio::test]
    #[ignore = "requires MOLTEN_S3_ENDPOINT and MOLTEN_S3_BUCKET"]
    async fn live_corrupt_remote_chunk_fails_without_verified_payload() {
        let endpoint = std::env::var("MOLTEN_S3_ENDPOINT").expect("endpoint");
        let bucket = std::env::var("MOLTEN_S3_BUCKET").expect("bucket");
        let chunk_dir = tempfile::tempdir().expect("chunk root");
        let chunk_root = crate::blocks::CapabilityChunkRoot::open(chunk_dir.path()).expect("chunk root");
        let object = crate::blocks::put_bytes_with_root(&chunk_root, "artifact", b"live", 4).expect("put");
        let tier_dir = tempfile::tempdir().expect("tier");
        let tier = LocalTier::open(tier_dir.path(), 4096, false).expect("tier");
        let mut client = CachedClient::connect(
            ClientConfig {
                endpoint,
                region: "us-east-1".to_string(),
                bucket,
                access_key: "molten".to_string(),
                secret_key: "molten".to_string(),
                session_token: None,
            },
            tier,
        )
        .expect("client");
        let profile = live_profile();
        let publication = publish_object_chunks(&profile, &chunk_root, &object.manifest_ref, &mut client, "objects")
            .await
            .expect("publish");
        client.put(&publication.keys[0], b"wrong").await.expect("overwrite");
        client
            .evict_local(&object_ref_from_key(&publication.keys[0]).expect("object ref"))
            .expect("force remote read");
        let command = crate::content_store_adapter::command(&profile, crate::content_store_adapter::CommandInput {
            operation_ref: live_reference("operation"),
            operation: ContentOperation::Get,
            manifest: &publication.manifest,
            range: None,
            submitted_tick: 0,
            deadline_tick: 10,
            retry_count: 0,
            cancelled: false,
            policy_refs: vec![live_reference("policy")],
        })
        .expect("command");
        let execution = fetch_object_chunks(
            FetchInput {
                profile: &profile,
                publication: &publication,
                command: &command,
                generation: 1,
                retained: None,
            },
            &mut client,
        )
        .await
        .expect("fetch");
        assert_eq!(execution.state.artifact.terminal, ContentTerminal::Failed);
        assert!(execution.verified_chunks.is_empty());
    }
}
