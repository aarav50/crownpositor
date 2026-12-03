use std::process::Child;

/// Waits for the child on a short-lived thread, so that it does not stay a
/// zombie after it exits.
pub fn reap_in_background(mut child: Child) {
    let spawned = std::thread::Builder::new()
        .name("reap-child".to_owned())
        .spawn(move || {
            let _ = child.wait();
        });
    if let Err(err) = spawned {
        tracing::warn!(%err, "failed to start the thread that reaps a child");
    }
}
