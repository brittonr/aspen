//! Shared OS shutdown-signal watcher for long-running CLI serve loops.

pub(crate) struct ShutdownSignalWatcher {
    cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ShutdownSignalWatcher {
    pub(crate) fn spawn(
        shutdown_handle: molten_node_host::serve_loop::ShutdownHandle,
        thread_name: &str,
    ) -> molten::failures::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(molten::failures::Failure::from)?;
        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name(String::from(thread_name))
            .spawn(move || {
                runtime.block_on(wait_for_shutdown_signal(shutdown_handle, cancel_rx));
            })
            .map_err(molten::failures::Failure::from)?;
        Ok(Self {
            cancel_tx: Some(cancel_tx),
            thread: Some(thread),
        })
    }
}

impl Drop for ShutdownSignalWatcher {
    fn drop(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

async fn wait_for_shutdown_signal(
    shutdown_handle: molten_node_host::serve_loop::ShutdownHandle,
    mut cancel_rx: tokio::sync::oneshot::Receiver<()>,
) {
    #[cfg(unix)]
    {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        tokio::select! {
            _ = &mut cancel_rx => {}
            _ = tokio::signal::ctrl_c() => {
                shutdown_handle.trigger();
            }
            _ = async {
                match sigterm.as_mut() {
                    Some(stream) => {
                        let _ = stream.recv().await;
                    }
                    None => std::future::pending::<()>().await,
                }
            } => {
                shutdown_handle.trigger();
            }
        }
    }
    #[cfg(not(unix))]
    {
        tokio::select! {
            _ = &mut cancel_rx => {}
            _ = tokio::signal::ctrl_c() => {
                shutdown_handle.trigger();
            }
        }
    }
}
