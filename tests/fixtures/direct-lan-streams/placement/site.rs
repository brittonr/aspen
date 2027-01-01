const SAME_HOST_CLAIM: &str = "native-child-output-not-two-host-or-kiln-qualification";
const TWO_HOST_CLAIM: &str = "two-host-child-output-bound-by-run-manifest-not-kiln-or-vm-qualification";

/// Where each role of one qualification case runs. Same-host keeps every role in one local
/// workspace with the fixed fixture keys. Two-host keeps the listener here and places client and
/// raw peers on the remote host, each side holding only its own provisioned secret and the other
/// side's public identity.
struct Placement<'a> {
    listener_ip: std::net::IpAddr,
    listener_port: u16,
    client_ip: std::net::IpAddr,
    listener_secret: Option<std::path::PathBuf>,
    client_secret: Option<std::path::PathBuf>,
    identities: Option<config::Identities>,
    remote: Option<&'a twohost::remote::Remote>,
}

impl Placement<'_> {
    fn same_host(bind_ip: std::net::IpAddr) -> Self {
        Self {
            listener_ip: bind_ip,
            listener_port: 0,
            client_ip: bind_ip,
            listener_secret: None,
            client_secret: None,
            identities: None,
            remote: None,
        }
    }

    fn listener_config(&self, case: &str, root: &std::path::Path) -> config::RoleConfig {
        config::RoleConfig {
            role: "listener".to_owned(),
            case: case.to_owned(),
            root: root.to_path_buf(),
            generation: 1,
            client_generation: 1,
            bind_ip: self.listener_ip,
            bind_port: self.listener_port,
            secret_path: self.listener_secret.clone(),
            identities: self.identities.clone(),
        }
    }

    fn client_config(&self, listener: &config::RoleConfig, root: std::path::PathBuf) -> config::RoleConfig {
        let mut client = listener.clone();
        client.root = root;
        client.bind_ip = self.client_ip;
        client.secret_path = self.client_secret.clone();
        client
    }

    fn site(&self, case: &str) -> TestResult<ClientSite<'_>> {
        match self.remote {
            None => Ok(ClientSite::Local),
            Some(remote) => Ok(ClientSite::Remote(remote, remote.case_root(case)?)),
        }
    }

    fn claim(&self) -> &'static str {
        if self.remote.is_some() {
            TWO_HOST_CLAIM
        } else {
            SAME_HOST_CLAIM
        }
    }
}

/// The client-side host of one case: the listener's own workspace, or a private remote case
/// directory.
#[octet::sealed_enum]
enum ClientSite<'a> {
    Local,
    Remote(&'a twohost::remote::Remote, std::path::PathBuf),
}

impl ClientSite<'_> {
    fn root(&self, local: &std::path::Path) -> std::path::PathBuf {
        match self {
            Self::Local => local.to_path_buf(),
            Self::Remote(_, root) => root.clone(),
        }
    }

    /// Copies a listener-side artifact (a published handoff) to the client host.
    fn push(&self, local: &std::path::Path, name: &str) -> TestResult {
        match self {
            Self::Local => Ok(()),
            Self::Remote(remote, root) => remote.write(&root.join(name), &std::fs::read(local.join(name))?),
        }
    }

    /// Copies a client-side artifact back into the listener workspace for checks and retention.
    fn fetch(&self, local: &std::path::Path, name: &str) -> TestResult {
        match self {
            Self::Local => Ok(()),
            Self::Remote(remote, root) => Ok(std::fs::write(local.join(name), remote.read(&root.join(name))?)?),
        }
    }

    fn spawn(
        &self,
        config: &config::RoleConfig,
        log: std::path::PathBuf,
        local: &std::path::Path,
    ) -> TestResult<OwnedChild> {
        match self {
            Self::Local => OwnedChild::spawn(&write_config(config)?, log, local),
            Self::Remote(remote, root) => remote.spawn_role(config, root, log),
        }
    }

    fn await_file(&self, child: &mut OwnedChild, local: &std::path::Path, name: &str) -> TestResult<Vec<u8>> {
        match self {
            Self::Local => child.await_file(&local.join(name)),
            Self::Remote(remote, root) => {
                let path = root.join(name);
                child.await_probe(|| remote.read_if_present(&path))
            }
        }
    }

    fn exists(&self, local: &std::path::Path, name: &str) -> TestResult<bool> {
        match self {
            Self::Local => Ok(local.join(name).exists()),
            Self::Remote(remote, root) => remote.exists(&root.join(name)),
        }
    }
}

/// Canonical native outputs the parent checked for one case, kept for a two-host run manifest.
#[derive(Default)]
struct CaseArtifacts {
    listener: Option<Vec<u8>>,
    client: Option<Vec<u8>>,
}
