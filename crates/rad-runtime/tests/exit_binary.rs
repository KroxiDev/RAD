use rad_client::connection::{Client, Endpoint};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const BINARY: &str = env!("CARGO_BIN_EXE_rad-runtime");

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("rad-exit-bin-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for sub in ["runtime", "home", "data", "empty-system", "config", "cache"] {
            fs::create_dir_all(base.join(sub)).unwrap();
            fs::set_permissions(base.join(sub), fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(base)
    }
    fn runtime(&self) -> PathBuf {
        self.0.join("runtime")
    }
    fn data(&self) -> PathBuf {
        self.0.join("data/rad")
    }
    fn command(&self) -> Command {
        let mut command = Command::new(BINARY);
        command
            .env_clear()
            .env("XDG_RUNTIME_DIR", self.runtime())
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("HOME", self.0.join("home"))
            .env("XDG_DATA_DIRS", self.0.join("empty-system"))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/nonexistent-rad-exit-private-bus",
            )
            .env("PATH", "/nonexistent-rad-exit-bin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        command
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn exit_code(command: &mut Command) -> (Option<i32>, String) {
    let output = command.output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[cfg(feature = "fixture-tests")]
mod serving {
    use super::*;
    use rustix::process::{Pid, Signal, kill_process};
    use std::{
        io::{ErrorKind, Read},
        os::unix::net::UnixDatagram,
    };

    fn start(sandbox: &Sandbox) -> (Running, Client) {
        start_with_command(sandbox, &mut sandbox.command())
    }

    fn start_with_command(sandbox: &Sandbox, command: &mut Command) -> (Running, Client) {
        let helper = Path::new(BINARY).with_file_name("rad-launcher-helper");
        assert!(helper.is_file(), "build the companion helper first");
        let mut child = Running(command.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(client) = Client::connect(&sandbox.runtime(), Endpoint::Editor) {
                return (child, client);
            }
            if let Some(status) = child.0.try_wait().unwrap() {
                panic!("runtime exited before ready: {status}");
            }
            assert!(Instant::now() < deadline, "runtime readiness timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn stop(mut child: Running) -> Option<i32> {
        kill_process(Pid::from_child(&child.0), Signal::TERM).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                return status.code();
            }
            assert!(Instant::now() < deadline, "shutdown timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn view(client: &mut Client, operation: &str) -> Value {
        let response = client.request(operation, json!({})).unwrap();
        assert!(response.error.is_none(), "{operation}: {response:?}");
        serde_json::to_value(&response.data).unwrap()
    }

    fn event_codes(log: &Value) -> Vec<(String, Option<String>)> {
        log["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                (
                    entry["code"].as_str().unwrap().to_owned(),
                    entry["subject"].as_str().map(str::to_owned),
                )
            })
            .collect()
    }

    fn notifying_command(sandbox: &Sandbox) -> (Command, UnixDatagram) {
        let path = sandbox.runtime().join("notify");
        let receiver = UnixDatagram::bind(&path).unwrap();
        let mut command = sandbox.command();
        command.env("NOTIFY_SOCKET", path);
        (command, receiver)
    }

    fn connect_after_readiness(sandbox: &Sandbox) -> (Running, Client) {
        let (mut command, receiver) = notifying_command(sandbox);
        receiver
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let child = Running(command.spawn().unwrap());
        let mut message = [0; 64];
        let count = receiver
            .recv(&mut message)
            .expect("receive readiness datagram");
        assert_eq!(&message[..count], b"READY=1");
        let client = Client::connect(&sandbox.runtime(), Endpoint::Editor).unwrap();
        (child, client)
    }

    #[test]
    fn readiness_is_announced_once_the_runtime_answers() {
        let sandbox = Sandbox::new("ready");
        let (running, mut client) = connect_after_readiness(&sandbox);
        view(&mut client, "status");
        drop(client);
        assert_eq!(stop(running), Some(0));
    }

    #[test]
    fn recovery_mode_announces_readiness() {
        let sandbox = Sandbox::new("ready-recovery");
        fs::create_dir(sandbox.data()).unwrap();
        fs::set_permissions(sandbox.data(), fs::Permissions::from_mode(0o755)).unwrap();
        let (running, mut client) = connect_after_readiness(&sandbox);
        assert_eq!(view(&mut client, "recovery")["cause"], "unsafe_folder");
        drop(client);
        assert_eq!(stop(running), Some(0));
    }

    #[test]
    fn startup_exits_never_announce_readiness() {
        let sandbox = Sandbox::new("ready-exit");
        let (first, client) = start(&sandbox);
        let (mut command, receiver) = notifying_command(&sandbox);
        receiver.set_nonblocking(true).unwrap();
        let (code, stderr) = exit_code(&mut command);
        assert_eq!(code, Some(75), "{stderr}");
        assert_eq!(
            receiver.recv(&mut [0; 64]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        drop(client);
        assert_eq!(stop(first), Some(0));

        let _locked = Locked::new(&sandbox.data().join("state.sqlite3"));
        let (code, stderr) = exit_code(&mut command);
        assert_eq!(code, Some(1), "{stderr}");
        assert_eq!(
            receiver.recv(&mut [0; 64]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    }

    #[test]
    fn an_unreachable_notification_socket_is_logged_and_the_runtime_keeps_serving() {
        let sandbox = Sandbox::new("notify-missing");
        let mut command = sandbox.command();
        command.env("NOTIFY_SOCKET", sandbox.runtime().join("missing"));
        let (mut running, mut client) = start_with_command(&sandbox, &mut command);
        view(&mut client, "status");
        drop(client);
        let mut stderr = running.0.stderr.take().unwrap();
        assert_eq!(stop(running), Some(0));
        let mut log = String::new();
        stderr.read_to_string(&mut log).unwrap();
        assert!(
            log.contains("rad-runtime: no se pudo avisar a systemd de que RAD está listo"),
            "{log}"
        );
    }

    #[test]
    fn a_second_instance_is_blocking_and_the_first_keeps_serving() {
        let sandbox = Sandbox::new("second");
        let (first, mut client) = start(&sandbox);
        let (code, stderr) = exit_code(&mut sandbox.command());
        assert_eq!(code, Some(75), "{stderr}");
        view(&mut client, "status");
        assert!(!sandbox.data().join("last-exit.json").exists());
        drop(client);
        assert_eq!(stop(first), Some(0));
    }

    #[test]
    fn an_unsafe_data_directory_keeps_the_runtime_in_recovery_and_writes_nothing_in_it() {
        let sandbox = Sandbox::new("data-unsafe");
        fs::create_dir(sandbox.data()).unwrap();
        fs::set_permissions(sandbox.data(), fs::Permissions::from_mode(0o755)).unwrap();
        let (running, mut client) = start(&sandbox);
        assert_eq!(
            view(&mut client, "recovery"),
            json!({
                "cause":"unsafe_folder",
                "actions":["details"],
                "detail":{"code":"unsafe_directory","counters_read":false}
            })
        );
        drop(client);
        assert_eq!(stop(running), Some(0));
        assert_eq!(fs::read_dir(sandbox.data()).unwrap().count(), 0);
    }

    /// Holds SQLite's PENDING byte of `database` for as long as it lives, as another
    /// process with the file open for writing would: opening it then reports `Busy`.
    struct Locked {
        _file: fs::File,
    }
    impl Locked {
        fn new(database: &Path) -> Self {
            use std::os::fd::AsRawFd;
            let file = fs::OpenOptions::new().write(true).open(database).unwrap();
            // SAFETY: `lock` is fully initialised and outlives the call.
            let result = unsafe {
                let mut lock: libc::flock = std::mem::zeroed();
                lock.l_type = libc::F_WRLCK as _;
                lock.l_whence = libc::SEEK_SET as _;
                lock.l_start = 0x4000_0000;
                lock.l_len = 512;
                libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock)
            };
            assert_eq!(result, 0, "the lock must be taken");
            Self { _file: file }
        }
    }

    #[test]
    fn an_unexpected_startup_failure_exits_1_and_the_next_start_reports_why_once() {
        let sandbox = Sandbox::new("startup");
        let (first, client) = start(&sandbox);
        drop(client);
        assert_eq!(stop(first), Some(0));
        let database = sandbox.data().join("state.sqlite3");
        assert!(!sandbox.data().join("last-exit.json").exists());
        let locked = Locked::new(&database);
        let (code, stderr) = exit_code(&mut sandbox.command());
        assert_eq!(code, Some(1), "{stderr}");
        assert!(stderr.contains("falló el arranque"), "{stderr}");
        let record: Value =
            serde_json::from_slice(&fs::read(sandbox.data().join("last-exit.json")).unwrap())
                .unwrap();
        assert_eq!(record["version"], 1);
        assert_eq!(record["code"], "startup");
        let at = record["at_unix_ms"].as_u64().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        assert!(now - at < 60_000, "{at} vs {now}");
        drop(locked);
        let (running, mut client) = start(&sandbox);
        let overview = view(&mut client, "overview");
        assert_eq!(overview["previous_exit"]["code"], "startup");
        assert_eq!(
            overview["previous_exit"]["at_unix_ms"],
            at.to_string(),
            "{overview}"
        );
        let status = view(&mut client, "status");
        assert_eq!(status["previous_exit"], overview["previous_exit"]);
        let log = event_codes(&view(&mut client, "runtime_log"));
        assert_eq!(
            log,
            [
                ("started".into(), None),
                ("previous_exit".into(), Some("startup".into()))
            ]
        );
        assert!(!sandbox.data().join("last-exit.json").exists());
        drop(client);
        assert_eq!(stop(running), Some(0));
        let (running, mut client) = start(&sandbox);
        assert!(view(&mut client, "overview").get("previous_exit").is_none());
        assert!(view(&mut client, "status").get("previous_exit").is_none());
        drop(client);
        assert_eq!(stop(running), Some(0));
    }
}
