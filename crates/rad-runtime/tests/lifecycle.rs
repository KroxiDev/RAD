use rad_runtime::lifecycle::notify_ready;
use std::{ffi::OsStr, fs, os::unix::net::UnixDatagram, path::PathBuf, time::Duration};

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn expect_ready(receiver: &UnixDatagram) {
    receiver
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut message = [0; 64];
    let count = receiver
        .recv(&mut message)
        .expect("receive readiness datagram");
    assert_eq!(&message[..count], b"READY=1");
    receiver.set_nonblocking(true).unwrap();
    assert_eq!(
        receiver.recv(&mut message).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

fn notification_directory(label: &str) -> Cleanup {
    use std::os::unix::fs::DirBuilderExt;
    let base = std::env::temp_dir().join(format!("rad-notify-{}-{label}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&base).unwrap();
    Cleanup(base)
}

#[test]
fn readiness_reaches_a_path_socket_as_one_ready_datagram() {
    let directory = notification_directory("path");
    let path = directory.0.join("notify");
    let receiver = UnixDatagram::bind(&path).unwrap();
    notify_ready(Some(path.as_os_str())).unwrap();
    expect_ready(&receiver);
}

#[test]
fn readiness_reaches_an_abstract_socket() {
    use std::os::{linux::net::SocketAddrExt, unix::net::SocketAddr};
    let name = format!("rad-notify-{}", std::process::id());
    let address = SocketAddr::from_abstract_name(&name).unwrap();
    let receiver = UnixDatagram::bind_addr(&address).unwrap();
    notify_ready(Some(OsStr::new(&format!("@{name}")))).unwrap();
    expect_ready(&receiver);
}

#[test]
fn without_a_notification_socket_readiness_is_a_no_op() {
    notify_ready(None).unwrap();
}

#[test]
fn unsupported_or_unreachable_notification_sockets_are_errors() {
    let directory = notification_directory("missing");
    let missing = directory.0.join("notify");
    for socket in [
        OsStr::new(""),
        OsStr::new("relative"),
        OsStr::new("vsock:1:2"),
        missing.as_os_str(),
    ] {
        assert!(notify_ready(Some(socket)).is_err(), "{socket:?}");
    }
}

#[test]
fn the_helper_does_not_inherit_the_notification_socket() {
    use std::process::Command;
    const STAGE: &str = "RAD_TEST_NOTIFY_SOCKET_STAGE";
    let executable = std::env::current_exe().unwrap();
    let mut command = match std::env::var(STAGE).as_deref() {
        Ok("helper") => {
            assert!(std::env::var_os("NOTIFY_SOCKET").is_none());
            return;
        }
        Ok("parent") => {
            let mut command = rad_runtime::lifecycle::helper_command(&executable);
            command.env(STAGE, "helper");
            command
        }
        _ => {
            let mut command = Command::new(&executable);
            command
                .env("NOTIFY_SOCKET", "/nonexistent")
                .env(STAGE, "parent");
            command
        }
    };
    let status = command
        .args([
            "--exact",
            "the_helper_does_not_inherit_the_notification_socket",
        ])
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn helper_child_does_not_inherit_blocked_shutdown_signals() {
    const CHILD: &str = "RAD_LIFECYCLE_SIGNAL_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let mut mask = unsafe { std::mem::zeroed::<libc::sigset_t>() };
        assert_eq!(
            unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, std::ptr::null(), &mut mask) },
            0
        );
        assert_eq!(unsafe { libc::sigismember(&mask, libc::SIGINT) }, 0);
        assert_eq!(unsafe { libc::sigismember(&mask, libc::SIGTERM) }, 0);
        return;
    }
    // Block only this test thread; child inherits its spawning thread's mask.
    let mut blocked = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    let mut original = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    unsafe {
        libc::sigemptyset(&mut blocked);
        libc::sigaddset(&mut blocked, libc::SIGINT);
        libc::sigaddset(&mut blocked, libc::SIGTERM);
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_BLOCK, &blocked, &mut original),
            0
        );
    }
    let result = rad_runtime::lifecycle::helper_command(&std::env::current_exe().unwrap())
        .args([
            "--exact",
            "helper_child_does_not_inherit_blocked_shutdown_signals",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .status();
    assert_eq!(
        unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &original, std::ptr::null_mut()) },
        0
    );
    assert!(result.unwrap().success());
}

#[cfg(feature = "fixture-tests")]
#[test]
fn binary_private_session_shutdown_and_corrupt_startup_enter_recovery_and_start_again() {
    use rad_client::connection::{Client, Endpoint};
    use rustix::process::{Pid, Signal, kill_process};
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let binary = env!("CARGO_BIN_EXE_rad-runtime");
    let helper = std::path::Path::new(binary).with_file_name("rad-launcher-helper");
    assert!(
        helper.is_file(),
        "build companion helper in the isolated harness first"
    );
    let base = std::env::temp_dir().join(format!(
        "rad-lifecycle-session-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _cleanup = Cleanup(base.clone());
    for sub in ["runtime", "home", "data", "empty-system", "config", "cache"] {
        fs::create_dir_all(base.join(sub)).unwrap();
        fs::set_permissions(base.join(sub), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let command = || {
        let mut c = Command::new(binary);
        c.env_clear()
            .env("XDG_RUNTIME_DIR", base.join("runtime"))
            .env("XDG_DATA_HOME", base.join("data"))
            .env("HOME", base.join("home"))
            .env("XDG_DATA_DIRS", base.join("empty-system"))
            .env("XDG_CONFIG_HOME", base.join("config"))
            .env("XDG_CACHE_HOME", base.join("cache"))
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/nonexistent-rad-lifecycle-private-bus",
            )
            .env("PATH", "/nonexistent-rad-lifecycle-bin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        c
    };
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = ChildGuard(command().spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut client = loop {
        if let Ok(client) = Client::connect(&base.join("runtime"), Endpoint::Editor) {
            break client;
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            use std::io::Read;
            let mut stderr = String::new();
            child
                .0
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut stderr)
                .unwrap();
            panic!("runtime exited before ready: {status}: {stderr}");
        }
        assert!(Instant::now() < deadline, "runtime readiness timeout");
        std::thread::sleep(Duration::from_millis(10));
    };
    let status = client.request("status", serde_json::json!({})).unwrap();
    assert!(status.error.is_none());
    drop(client);
    kill_process(Pid::from_child(&child.0), Signal::TERM).unwrap();
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "shutdown readiness timeout");
        std::thread::sleep(Duration::from_millis(10));
    }
    let database = base.join("data/rad/state.sqlite3");
    assert!(database.is_file());
    let invalid = b"not a sqlite database; preserve this material";
    fs::write(&database, invalid).unwrap();
    let mut child = ChildGuard(command().spawn().unwrap());
    let mut client = loop {
        if let Ok(client) = Client::connect(&base.join("runtime"), Endpoint::Editor) {
            break client;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "a damaged database must not end the runtime"
        );
        assert!(Instant::now() < deadline, "recovery readiness timeout");
        std::thread::sleep(Duration::from_millis(10));
    };
    let view = client.request("recovery", serde_json::json!({})).unwrap();
    assert_eq!(
        serde_json::to_value(&view.data).unwrap()["cause"],
        "unreadable"
    );
    let refused = client.request("overview", serde_json::json!({})).unwrap();
    assert_eq!(refused.error.unwrap().code, "recovery_required");
    assert_eq!(fs::read(&database).unwrap(), invalid);
    let reset = client
        .request("recovery_reset", serde_json::json!({"confirm":true}))
        .unwrap();
    assert_eq!(reset.status, rad_client::response::Status::Applied);
    let evidence: Vec<_> = fs::read_dir(base.join("data/rad"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("state.sqlite3.damaged-")
        })
        .collect();
    assert_eq!(evidence.len(), 1);
    assert_eq!(fs::read(&evidence[0]).unwrap(), invalid);
    assert!(child.0.try_wait().unwrap().is_none());
    let overview = client.request("overview", serde_json::json!({})).unwrap();
    assert!(overview.error.is_none(), "{overview:?}");
    drop(client);
    kill_process(Pid::from_child(&child.0), Signal::TERM).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < end, "shutdown readiness timeout");
        std::thread::sleep(Duration::from_millis(10));
    }
}
