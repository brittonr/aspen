use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

use super::*;

#[tokio::test]
async fn command_local_hit_makes_no_remote_request() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let directory = tempfile::tempdir().expect("tier");
    let mut client = client(
        format!("http://{}", listener.local_addr().expect("address")),
        LocalTier::open(directory.path(), 5, false).expect("tier"),
    );
    client.cache_verified(b"hello").expect("cache");
    let (profile, publication, command) = fixture(ContentOperation::Get);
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
    .expect("local hit");
    assert_eq!(execution.state.artifact.terminal, ContentTerminal::Verified);
    assert_eq!(execution.verified_chunks[0].bytes, b"hello");
    assert_eq!(client.local_tier_bytes(), 5);
    assert!(tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept()).await.is_err());
}

#[tokio::test]
async fn put_faults_use_shared_terminal_classifier() {
    for (response, expected) in [
        (&b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"[..], ContentTerminal::Durable),
        (
            &b"HTTP/1.1 503 SlowDown\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"[..],
            ContentTerminal::Retryable,
        ),
        (&b""[..], ContentTerminal::Uncertain),
        (
            &b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"[..],
            ContentTerminal::Failed,
        ),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let endpoint = format!("http://{}", listener.local_addr().expect("address"));
        let response = response.to_vec();
        let fixture_ref = crate::codec::content_ref_from_bytes(&response);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0; 4096];
            let _ = socket.read(&mut buffer).await.expect("read");
            socket.write_all(&response).await.expect("response");
        });
        let directory = tempfile::tempdir().expect("tier");
        let mut client = client(endpoint, LocalTier::open(directory.path(), 5, false).expect("tier"));
        let (profile, publication, command) = fixture(ContentOperation::Put);
        let result = execute_object_put(
            FetchInput {
                profile: &profile,
                publication: &publication,
                command: &command,
                generation: 1,
                retained: None,
            },
            &[b"hello".to_vec()],
            &mut client,
        )
        .await
        .expect("put outcome");
        assert_eq!(result.state.artifact.terminal, expected);
        assert!(result.verified_chunks.is_empty());
        if expected != ContentTerminal::Durable {
            assert_eq!(client.local_tier_bytes(), 0);
        }
        let value = crate::codec::record("content-store-mock-put-parity-v1", vec![
            crate::codec::string(&fixture_ref),
            crate::codec::string(
                bind_command(
                    &profile,
                    &publication.manifest,
                    &command,
                    molten_core::content_store_adapter::ContentBacklog {
                        active_operations: 0,
                        queued_bytes: 0,
                    },
                )
                .expect("command digest")
                .artifact_ref,
            ),
            crate::codec::string(&result.state.artifact_ref),
            crate::codec::string(result.state.artifact.terminal.as_str()),
            crate::codec::u64_value(client.local_tier_bytes()),
            crate::codec::string("http-mock-not-live-provider-or-multipart-wire-evidence"),
        ]);
        retain_receipt(&format!("mock-put-{}.preserves", result.state.artifact.terminal.as_str()), &value);
        server.await.expect("server");
    }
}

#[tokio::test]
async fn put_timeout_remains_uncertain_without_local_growth() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let endpoint = format!("http://{}", listener.local_addr().expect("address"));
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0; 4096];
        let _ = socket.read(&mut buffer).await.expect("read put");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        drop(socket);
    });
    let directory = tempfile::tempdir().expect("tier");
    let mut client = CachedClient::connect_with_timeout(
        ClientConfig {
            endpoint,
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        },
        LocalTier::open(directory.path(), 5, false).expect("tier"),
        std::time::Duration::from_millis(20),
    )
    .expect("client");
    let (profile, publication, command) = fixture(ContentOperation::Put);
    let result = execute_object_put(
        FetchInput {
            profile: &profile,
            publication: &publication,
            command: &command,
            generation: 1,
            retained: None,
        },
        &[b"hello".to_vec()],
        &mut client,
    )
    .await
    .expect("put outcome");
    assert_eq!(result.state.artifact.terminal, ContentTerminal::Uncertain);
    assert_eq!(result.state.artifact.failure, Some(ContentFailure::Timeout));
    assert!(result.verified_chunks.is_empty());
    assert_eq!(client.local_tier_bytes(), 0);
    let value = crate::codec::record("content-store-mock-put-timeout-v1", vec![
        crate::codec::string(&result.state.artifact_ref),
        crate::codec::string(
            bind_command(
                &profile,
                &publication.manifest,
                &command,
                molten_core::content_store_adapter::ContentBacklog {
                    active_operations: 0,
                    queued_bytes: 0,
                },
            )
            .expect("command digest")
            .artifact_ref,
        ),
        crate::codec::u64_value(20),
        crate::codec::string("timeout-uncertain-no-implicit-retry"),
    ]);
    retain_receipt("mock-put-timeout.preserves", &value);
    server.await.expect("server");
}

#[tokio::test]
async fn remote_lifecycle_loss_of_protected_chunk_fails_even_with_local_copy() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let endpoint = format!("http://{}", listener.local_addr().expect("address"));
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0; 4096];
        let _ = socket.read(&mut buffer).await.expect("request");
        socket
            .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .await
            .expect("missing");
    });
    let directory = tempfile::tempdir().expect("tier");
    let mut client = client(endpoint, LocalTier::open(directory.path(), 5, false).expect("tier"));
    client.cache_verified(b"hello").expect("cache");
    let (_, publication, _) = fixture(ContentOperation::Get);
    let chunk_ref = &publication.manifest.chunks[0].chunk_ref;
    let mut retention = Retention::default();
    retention.protect(chunk_ref);
    assert!(audit_protected_object(&client, &retention, &publication.keys[0], chunk_ref, 5).await.is_err());
    assert!(client.contains(&reference("hello")).expect("local copy exists"));
    server.await.expect("server");
}
