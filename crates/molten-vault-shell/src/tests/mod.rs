use base64::Engine;

mod http;
mod iroh;
mod persistence;
mod threshold_uki;
#[cfg(unix)]
mod unix_socket;

fn decode_b64(value: &serde_json::Value, field: &str) -> Vec<u8> {
    let encoded = value.get(field).and_then(serde_json::Value::as_str).expect("base64 field present");
    base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).expect("valid base64")
}

fn scan_dir_for_substring(dir: &std::path::Path, needle: &[u8]) -> bool {
    let entries = std::fs::read_dir(dir).expect("read state dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            if scan_dir_for_substring(&path, needle) {
                return true;
            }
        } else if path.is_file() {
            let data = std::fs::read(&path).expect("read state file");
            if data.windows(needle.len()).any(|window| window == needle) {
                return true;
            }
        }
    }
    false
}

async fn spawn_http_vault(
    state_dir: &std::path::Path,
    kek_file: &std::path::Path,
) -> (crate::VaultHttpServer, crate::VaultHttpClient, std::sync::Arc<crate::VaultStore>) {
    let store = std::sync::Arc::new(crate::VaultStore::open(state_dir, kek_file).expect("open store"));
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store));
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback addr");
    let server = crate::VaultHttpServer::bind(addr, service).await.expect("bind http");
    let url = format!("http://{}", server.local_addr());
    let client = crate::VaultHttpClient::new(&url).expect("client");
    (server, client, store)
}
