pub(in super::super) async fn exchange_at(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
    endpoint: std::net::SocketAddr,
) -> super::super::super::protocol::Response {
    let forwarded = request.clone();
    debug_assert_ne!(endpoint.port(), 0);
    debug_assert!(!request.run_id.is_empty());
    let mut task = tokio::task::spawn_blocking(move || super::super::super::client::forward_at(&forwarded, endpoint));
    loop {
        tokio::select! {
            result = &mut task => return match result {
                Ok(response) => response,
                Err(error) => super::super::super::protocol::uncertain(request, error.to_string()),
            },
            event = host.timers.recv() => {
                let Some(event) = event else { return super::super::super::protocol::uncertain(request, "timer-closed".into()); };
                if let Err(error) = super::runtime::dispatch::apply(host, event).await { return super::super::super::protocol::uncertain(request, error.to_string()); }
            }
            event = host.ingress.next() => {
                match event {
                    Ok(event) => if let Err(error) = super::runtime::dispatch::apply(host, event.event).await { return super::super::super::protocol::uncertain(request, error.to_string()); },
                    Err(error) => return super::super::super::protocol::uncertain(request, error.to_string()),
                }
            }
        }
        while host.observations.try_recv().is_ok() {}
    }
}
