use rad_editor::notices::Notices;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{
        fs::DirBuilderExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(2);
const SESSION: &str = "00000000000000000000000000000001";

struct Runtime(PathBuf);
impl Drop for Runtime {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn request(stream: &mut UnixStream, operation: &str) -> Value {
    let mut header = [0; 4];
    stream.read_exact(&mut header).unwrap();
    let mut bytes = vec![0; u32::from_be_bytes(header) as usize];
    stream.read_exact(&mut bytes).unwrap();
    let frame: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(frame["op"], operation);
    frame["id"].clone()
}
fn respond(stream: &mut UnixStream, id: Value, data: Value) {
    let bytes = serde_json::to_vec(
        &json!({"v":1,"id":id,"session_id":SESSION,"status":"ok","data":data,"error":null}),
    )
    .unwrap();
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .unwrap();
    stream.write_all(&bytes).unwrap();
}

#[test]
fn dropping_notices_interrupts_the_handshake_and_an_idle_subscription() {
    let path = std::env::temp_dir().join(format!("rad-notices-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let runtime = Runtime(path);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(runtime.0.join("rad"))
        .unwrap();
    let listener = UnixListener::bind(runtime.0.join("rad/editor.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut blocked = Vec::new();
    for phase in ["hello", "subscribe", "recv"] {
        let (wake, ready) = mpsc::channel();
        let notices = Notices::start(runtime.0.clone(), move || wake.send(()).unwrap());
        let deadline = Instant::now() + LIMIT;
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(1))
                }
                Err(e) => panic!("accept: {e}"),
            }
        };
        stream.set_read_timeout(Some(LIMIT)).unwrap();
        let hello = request(&mut stream, "hello");
        if phase != "hello" {
            let limits: Value =
                serde_json::from_str(include_str!("../../rad-api/vectors/limits-v1.json")).unwrap();
            respond(
                &mut stream,
                hello,
                json!({"protocol":1,"session_id":SESSION,"limits":limits,"capabilities":[]}),
            );
            let subscribe = request(&mut stream, "subscribe");
            if phase == "recv" {
                respond(&mut stream, subscribe, json!({}));
                ready.recv_timeout(LIMIT).unwrap();
                assert_eq!(notices.take().0, Some(true));
            }
        }
        let (done, closed) = mpsc::channel();
        let closer = thread::spawn(move || {
            drop(notices);
            done.send(()).unwrap();
        });
        if closed.recv_timeout(LIMIT).is_err() || !matches!(stream.read(&mut [0]), Ok(0)) {
            blocked.push(phase);
        }
        drop(stream);
        closer.join().unwrap();
    }
    assert!(blocked.is_empty(), "shutdown blocked in {blocked:?}");
}
