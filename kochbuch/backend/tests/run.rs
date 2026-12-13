//! The Supervisor stops add-ons with SIGTERM; a clean stop must exit with code 0.
#![cfg(unix)]

use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;

#[test]
fn sigterm_exits_cleanly_with_code_0() {
    let data = std::env::temp_dir().join(format!("kochbuch-run-{}", std::process::id()));
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kochbuch"))
        .env("KOCHBUCH_DATA", &data)
        .env("KOCHBUCH_HOST", "127.0.0.1")
        .env("KOCHBUCH_PORT", port.to_string())
        .spawn()
        .unwrap();
    let started = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        TcpStream::connect(("127.0.0.1", port)).is_ok()
    });
    if !started {
        child.kill().unwrap();
        panic!("server did not start");
    }
    assert!(Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap().success());
    let status = child.wait().unwrap();
    let _ = std::fs::remove_dir_all(data);
    assert_eq!(status.code(), Some(0));
}
