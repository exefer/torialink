pub mod models;

#[cfg(unix)]
pub async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    let (mut s1, mut s2, mut s3) = (
        signal(SignalKind::hangup()).unwrap(),
        signal(SignalKind::interrupt()).unwrap(),
        signal(SignalKind::terminate()).unwrap(),
    );

    tokio::select! {
        _ = s1.recv() => {},
        _ = s2.recv() => {},
        _ = s3.recv() => {},
    }
}

#[cfg(windows)]
pub async fn shutdown_signal() {
    use tokio::signal::windows;

    let (mut s1, mut s2) = (windows::ctrl_c().unwrap(), windows::ctrl_break().unwrap());

    tokio::select! {
        _ = s1.recv() => {},
        _ = s2.recv() => {},
    }
}
