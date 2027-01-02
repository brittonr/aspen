use base64::Engine;

mod meshlink;
mod persistence;
mod rest;
#[cfg(unix)]
mod uds;
mod unseal;

fn decode_b64(value: &serde_json::Value, field: &str) -> Vec<u8> {
    let encoded = value.get(field).and_then(serde_json::Value::as_str).expect("base64 field present");
    base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).expect("valid base64")
}

fn scan_dir_for_substring(dir: &std::path::Path, needle: &[u8]) -> bool {
    const MAX_SCAN_DIRS: usize = 4_096;
    assert!(!needle.is_empty());
    let mut pending = Vec::with_capacity(64);
    pending.push(dir.to_path_buf());
    while let Some(current) = pending.pop() {
        let entries = std::fs::read_dir(&current).expect("read state dir");
        for entry in entries {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                assert!(pending.len() < MAX_SCAN_DIRS, "state dir walk exceeded bound {MAX_SCAN_DIRS}");
                pending.push(path);
            } else if path.is_file() {
                let data = std::fs::read(&path).expect("read state file");
                if data.windows(needle.len()).any(|window| window == needle) {
                    return true;
                }
            }
        }
    }
    false
}

async fn spawn_http_authority(
    state_dir: &std::path::Path,
    kek_file: &std::path::Path,
) -> (crate::AuthorityHttpServer, crate::AuthorityHttpClient, std::sync::Arc<crate::SecretStore>) {
    let store = std::sync::Arc::new(crate::SecretStore::open(state_dir, kek_file).expect("open store"));
    let service = crate::SecretAuthorityService::new(std::sync::Arc::clone(&store));
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback addr");
    let server = crate::AuthorityHttpServer::bind(addr, service).await.expect("bind http");
    let url = format!("http://{}", server.local_addr());
    let client = crate::AuthorityHttpClient::new(&url).expect("client");
    (server, client, store)
}
