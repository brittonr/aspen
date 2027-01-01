use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

use super::*;

#[test]
fn signing_matches_the_published_sigv4_example_vector() {
    let key = super::support::signing_key("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", "20120215", "us-east-1");
    assert_eq!(hex::encode(key), "f22dfcb5da3bb8d6c924d26e9bb28e9f96ba691a1b1791d907c06f10ede94251");
}

#[tokio::test]
async fn put_and_get_are_bounded_and_signed() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept put");
        let request = read_request(&mut socket).await;
        assert!(request.contains("PUT /bucket/objects/one"));
        assert!(request.contains("AWS4-HMAC-SHA256 Credential=access/"));
        assert!(request.contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date"));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .await
            .expect("put response");
        let (mut socket, _) = listener.accept().await.expect("accept head");
        let request = read_request(&mut socket).await;
        assert!(request.contains("HEAD /bucket/objects/one"));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\n")
            .await
            .expect("head response");
        let (mut socket, _) = listener.accept().await.expect("accept get");
        let request = read_request(&mut socket).await;
        assert!(request.contains("GET /bucket/objects/one"));
        socket
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello")
            .await
            .expect("get response");
    });
    let store = Client::connect(ClientConfig {
        endpoint: format!("http://{address}"),
        region: "us-east-1".to_string(),
        bucket: "bucket".to_string(),
        access_key: "access".to_string(),
        secret_key: "secret".to_string(),
        session_token: None,
    })
    .expect("store");
    let observation = store.put("objects/one", b"hello").await.expect("put");
    assert_eq!(observation.bytes, 5);
    assert_eq!(store.head("objects/one").await.expect("head"), Some(5));
    assert_eq!(store.get("objects/one").await.expect("get"), b"hello");
    server.await.expect("server");
}

#[test]
fn hostnames_are_not_admitted() {
    let config = ClientConfig {
        endpoint: "http://localhost:9000".to_string(),
        region: "us-east-1".to_string(),
        bucket: "bucket".to_string(),
        access_key: "access".to_string(),
        secret_key: "secret".to_string(),
        session_token: None,
    };
    assert!(Client::connect(config).is_err());
}

// r[verify molten.content_store_adapter.streaming_bounds]
#[test]
fn plain_http_is_admitted_only_for_loopback_endpoints() {
    for (endpoint, is_admitted) in [
        ("http://127.0.0.1:9000", true),
        ("http://[::1]:9000", true),
        ("http://10.0.0.1:9000", false),
        ("http://[2001:db8::1]:9000", false),
        ("https://10.0.0.1:9000", true),
        ("https://[2001:db8::1]:9000", true),
    ] {
        let config = ClientConfig {
            endpoint: endpoint.to_string(),
            region: "us-east-1".to_string(),
            bucket: "bucket".to_string(),
            access_key: "access".to_string(),
            secret_key: "secret".to_string(),
            session_token: None,
        };
        assert_eq!(Client::connect(config).is_ok(), is_admitted, "{endpoint}");
    }
}

// r[verify molten.content_store_adapter.streaming_bounds]
#[tokio::test]
async fn chunked_get_without_content_length_stops_at_the_bound() {
    const MAX_BYTES: u64 = 8;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let address = listener.local_addr().expect("address");
    let server = tokio::spawn(async move {
        for body in [
            &b"4\r\nabcd\r\n4\r\nefgh\r\n0\r\n\r\n"[..],
            &b"4\r\nabcd\r\n5\r\nefghi\r\n0\r\n\r\n"[..],
        ] {
            let (mut socket, _) = listener.accept().await.expect("accept get");
            assert!(read_request(&mut socket).await.contains("GET /bucket/objects/one"));
            socket
                .write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n")
                .await
                .expect("headers");
            // A server may keep sending; the client must stop reading once the bound is crossed.
            let _ = socket.write_all(body).await;
        }
    });
    let client = Client::connect(ClientConfig {
        endpoint: format!("http://{address}"),
        region: "us-east-1".to_string(),
        bucket: "bucket".to_string(),
        access_key: "access".to_string(),
        secret_key: "secret".to_string(),
        session_token: None,
    })
    .expect("client");
    assert_eq!(client.get_bounded("objects/one", MAX_BYTES).await, Ok(b"abcdefgh".to_vec()));
    assert_eq!(
        client.get_bounded("objects/one", MAX_BYTES).await,
        Err(molten_core::content_store_adapter::ContentFailure::TruncatedChunk)
    );
    server.await.expect("server");
}

#[tokio::test]
async fn connection_cap_denies_before_dispatch() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let client = Client::connect(ClientConfig {
        endpoint: format!("http://{}", listener.local_addr().expect("address")),
        region: "us-east-1".to_string(),
        bucket: "bucket".to_string(),
        access_key: "access".to_string(),
        secret_key: "secret".to_string(),
        session_token: None,
    })
    .expect("client");
    assert_eq!(client.policy().max_remote_connections, 1);
    let _held = client.request_slot.try_acquire().expect("occupy connection budget");
    assert_eq!(
        client.get_classified("objects/one").await,
        Err(molten_core::content_store_adapter::ContentFailure::Overload)
    );
    assert!(tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept()).await.is_err());
}

async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        let read = socket.read(&mut chunk).await.expect("read");
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&buffer).into_owned()
}
