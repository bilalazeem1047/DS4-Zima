//! The connection to the core: a background thread owns the pipe (or the
//! in-process mock) and talks to the UI over `std::sync::mpsc`.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::protocol::{Event, Req, Request, CLIENT, PROTO};
use eframe::egui::Context;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
#[cfg(windows)]
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long to wait for a freshly launched core to open its pipe.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_EVERY: Duration = Duration::from_millis(250);
const HELLO_ID: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub enum ConnState {
    /// Looking for the pipe.
    Connecting,
    /// The pipe was missing; the core was started and we are waiting for it.
    Launching,
    Connected { core: String },
    /// Gave up (or the core said it is busy); the UI offers Retry.
    Failed(String),
    /// The pipe closed after being connected.
    Lost,
    /// The core was not started: the .NET 10 Desktop Runtime is missing or too old.
    NeedsRuntime,
}

pub enum CoreEvent {
    State(ConnState),
    Msg(Event),
}

pub enum Cmd {
    Send(u32, Req),
    Retry,
    Shutdown,
}

/// The UI's end: send requests, drain events.
pub struct Core {
    tx: Sender<Cmd>,
    pub rx: Receiver<CoreEvent>,
    next_id: u32,
}

impl Core {
    pub fn from_parts(tx: Sender<Cmd>, rx: Receiver<CoreEvent>) -> Core {
        Core { tx, rx, next_id: HELLO_ID + 1 }
    }

    /// Sends a request; returns its id so the caller can match the reply.
    pub fn send(&mut self, req: Req) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        // a closed channel means the thread is gone (app is exiting)
        let _ = self.tx.send(Cmd::Send(id, req));
        id
    }

    pub fn retry(&self) {
        let _ = self.tx.send(Cmd::Retry);
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
    }
}

/// Starts the real pipe client (Windows) or the mock (anywhere).
pub fn spawn(ctx: &Context, mock: bool) -> Core {
    let (cmd_tx, cmd_rx) = channel();
    let (ev_tx, ev_rx) = channel();
    let ctx = ctx.clone();
    if mock || !cfg!(windows) {
        std::thread::spawn(move || crate::mock::run(cmd_rx, ev_tx, ctx));
        Core::from_parts(cmd_tx, ev_rx)
    } else {
        std::thread::spawn(move || manager(cmd_rx, ev_tx, ctx));
        Core::from_parts(cmd_tx, ev_rx)
    }
}

/// Where the core lives: `DS4ZIMA_CORE_DIR`, else `../core` next to the exe.
pub fn core_dir(env: Option<String>, exe: Option<PathBuf>) -> Option<PathBuf> {
    core_dir_with(env, exe, |p| p.is_file())
}

/// Where the core lives: `DS4ZIMA_CORE_DIR` if set, else the first of
/// `core\` or `out\core\` (a source checkout) that holds DS4Windows.exe,
/// beside the UI exe or in any of its five nearest parent folders.
pub fn core_dir_with(
    env: Option<String>,
    exe: Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(d) = env.filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let start = exe?.parent()?.to_path_buf();
    for dir in start.ancestors().take(6) {
        for sub in [["core"].as_slice(), ["out", "core"].as_slice()] {
            let cand = sub.iter().fold(dir.to_path_buf(), |p, s| p.join(s));
            if exists(&cand.join("DS4Windows.exe")) {
                return Some(cand);
            }
        }
    }
    None
}

/// Retries `open` until it works or `timeout` passes; calls `launch` once
/// the first time the pipe is missing. `tick` runs between attempts and may
/// abort the wait by returning false.
pub fn connect_with_retry<T>(
    mut open: impl FnMut() -> io::Result<T>,
    mut launch: impl FnMut() -> io::Result<()>,
    mut tick: impl FnMut(bool) -> bool,
    timeout: Duration,
    every: Duration,
) -> Result<T, String> {
    let start = Instant::now();
    let mut launched = false;
    loop {
        match open() {
            Ok(t) => return Ok(t),
            Err(e) if is_missing(&e) => {
                if !launched {
                    launched = true;
                    launch().map_err(|e| format!("Could not start the core: {e}"))?;
                }
            }
            Err(e) if is_busy(&e) => {}
            Err(e) => return Err(format!("Could not open the core pipe: {e}")),
        }
        if start.elapsed() >= timeout {
            return Err(if launched {
                "The core did not start in time.".into()
            } else {
                "The core pipe did not appear.".into()
            });
        }
        if !tick(launched) {
            return Err("Cancelled.".into());
        }
        std::thread::sleep(every);
    }
}

fn is_missing(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

/// ERROR_PIPE_BUSY: all instances are in use for a moment.
fn is_busy(e: &io::Error) -> bool {
    e.raw_os_error() == Some(231)
}

pub enum SessionEnd {
    Closed,
    Shutdown,
}

/// One connected session: hello, then requests out and events in until the
/// pipe closes. Generic over the transport so it can be tested.
pub fn run_session<R, W>(reader: R, mut writer: W, cmds: &Receiver<Cmd>, tx: &Sender<CoreEvent>, ctx: &Context) -> SessionEnd
where
    R: Read + Send + 'static,
    W: Write,
{
    let (done_tx, done_rx) = channel::<()>();
    {
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let ev = match Event::parse(&line) {
                    Ok(ev) => ev,
                    Err(e) => {
                        eprintln!("core sent an unreadable line ({e}): {line}");
                        continue;
                    }
                };
                let out = match &ev {
                    Event::Ok { id, rest } if *id == HELLO_ID => {
                        let core = rest.get("core").and_then(|c| c.as_str()).unwrap_or("?").to_owned();
                        CoreEvent::State(ConnState::Connected { core })
                    }
                    Event::Busy => CoreEvent::State(ConnState::Failed("Another DS4 Zima window is already connected.".into())),
                    _ => CoreEvent::Msg(ev),
                };
                let busy = matches!(out, CoreEvent::State(ConnState::Failed(_)));
                if tx.send(out).is_err() {
                    break;
                }
                ctx.request_repaint();
                if busy {
                    break;
                }
            }
            let _ = done_tx.send(());
        });
    }
    let hello = Req::Hello { proto: PROTO, client: CLIENT.into() };
    if write_line(&mut writer, HELLO_ID, &hello).is_err() {
        return SessionEnd::Closed;
    }
    loop {
        match cmds.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Send(id, req)) => {
                if write_line(&mut writer, id, &req).is_err() {
                    return SessionEnd::Closed;
                }
            }
            Ok(Cmd::Retry) => {}
            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => return SessionEnd::Shutdown,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if done_rx.try_recv().is_ok() {
            return SessionEnd::Closed;
        }
    }
}

fn write_line<W: Write>(w: &mut W, id: u32, req: &Req) -> io::Result<()> {
    let mut line = Request { id, req }.to_line();
    line.push('\n');
    w.write_all(line.as_bytes())?;
    w.flush()
}

fn emit(tx: &Sender<CoreEvent>, ctx: &Context, s: ConnState) -> bool {
    let ok = tx.send(CoreEvent::State(s)).is_ok();
    ctx.request_repaint();
    ok
}

/// The thread that owns the pipe for the life of the app (Windows).
#[cfg(windows)]
fn manager(cmds: Receiver<Cmd>, tx: Sender<CoreEvent>, ctx: Context) {
    'outer: loop {
        if !emit(&tx, &ctx, ConnState::Connecting) {
            return;
        }
        let dir = core_dir(std::env::var("DS4ZIMA_CORE_DIR").ok(), std::env::current_exe().ok());
        let mut shutdown = false;
        let mut needs_runtime = false;
        let res = connect_with_retry(
            winpipe::open,
            || {
                if dir.as_deref().is_some_and(crate::runtime::missing) {
                    needs_runtime = true;
                    return Err(io::ErrorKind::Unsupported.into());
                }
                winpipe::launch(dir.as_deref())
            },
            |launched| {
                if launched {
                    let _ = emit(&tx, &ctx, ConnState::Launching);
                }
                // drop requests made while there is no core; honour shutdown
                while let Ok(c) = cmds.try_recv() {
                    if matches!(c, Cmd::Shutdown) {
                        shutdown = true;
                    }
                }
                !shutdown
            },
            LAUNCH_TIMEOUT,
            RETRY_EVERY,
        );
        if shutdown {
            return;
        }
        match res {
            Ok(file) => {
                let file = Arc::new(file);
                let end = run_session(winpipe::PipeReader(file.clone()), &*file, &cmds, &tx, &ctx);
                match end {
                    SessionEnd::Shutdown => return,
                    SessionEnd::Closed => {
                        // keep a Failed state (busy) visible; otherwise note the loss
                        if !emit(&tx, &ctx, ConnState::Lost) {
                            return;
                        }
                    }
                }
            }
            Err(msg) => {
                let state = if needs_runtime { ConnState::NeedsRuntime } else { ConnState::Failed(msg) };
                if !emit(&tx, &ctx, state) {
                    return;
                }
            }
        }
        // wait for the user to press Retry
        loop {
            match cmds.recv() {
                Ok(Cmd::Retry) => continue 'outer,
                Ok(Cmd::Shutdown) | Err(_) => return,
                Ok(Cmd::Send(..)) => {}
            }
        }
    }
}

#[cfg(not(windows))]
fn manager(_cmds: Receiver<Cmd>, _tx: Sender<CoreEvent>, _ctx: Context) {}

#[cfg(windows)]
mod winpipe {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::path::Path;

    extern "system" {
        fn PeekNamedPipe(
            pipe: *mut core::ffi::c_void,
            buf: *mut core::ffi::c_void,
            size: u32,
            read: *mut u32,
            avail: *mut u32,
            left: *mut u32,
        ) -> i32;
    }

    pub fn open() -> io::Result<File> {
        OpenOptions::new().read(true).write(true).open(crate::protocol::PIPE_NAME)
    }

    pub fn launch(dir: Option<&Path>) -> io::Result<()> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = dir.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "DS4Windows.exe not found in core\\ or out\\core\\ near DS4Zima.exe; set DS4ZIMA_CORE_DIR",
            )
        })?;
        std::process::Command::new(dir.join("DS4Windows.exe"))
            .args(["--headless", "--exit-with-ui"])
            .current_dir(dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
    }

    /// A pipe handle opened synchronously serialises reads and writes, so a
    /// blocking read would stall every request. Reading only when
    /// PeekNamedPipe reports data keeps the handle free for writing.
    pub struct PipeReader(pub Arc<File>);

    impl Read for PipeReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            loop {
                let mut avail = 0u32;
                // SAFETY: the handle is valid while the Arc lives; only the
                // `avail` out-pointer is given.
                let ok = unsafe {
                    PeekNamedPipe(
                        self.0.as_raw_handle(),
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut avail,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Ok(0); // broken pipe: the core went away
                }
                if avail > 0 {
                    return (&*self.0).read(buf);
                }
                std::thread::sleep(Duration::from_millis(4));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[cfg(unix)]
    use std::os::unix::net::UnixStream;

    #[test]
    fn core_dir_prefers_env() {
        assert_eq!(core_dir(Some("C:/x".into()), None), Some(PathBuf::from("C:/x")));
        assert_eq!(core_dir(Some(String::new()), None), None);
        // packaged: core\ beside the exe
        let d = core_dir_with(None, Some(PathBuf::from("/a/b/DS4Zima.exe")), |p| {
            p == Path::new("/a/b/core/DS4Windows.exe")
        });
        assert_eq!(d, Some(PathBuf::from("/a/b/core")));
        // source checkout: ui/target/release/DS4Zima.exe -> out/core
        let d = core_dir_with(None, Some(PathBuf::from("/s/ui/target/release/DS4Zima.exe")), |p| {
            p == Path::new("/s/out/core/DS4Windows.exe")
        });
        assert_eq!(d, Some(PathBuf::from("/s/out/core")));
        // nothing found
        assert_eq!(core_dir_with(None, Some(PathBuf::from("/x/DS4Zima.exe")), |_| false), None);
    }

    #[test]
    fn retry_launches_once_then_connects() {
        let tries = Cell::new(0);
        let launches = Cell::new(0);
        let r = connect_with_retry(
            || {
                tries.set(tries.get() + 1);
                if tries.get() < 4 {
                    Err(io::Error::from(io::ErrorKind::NotFound))
                } else {
                    Ok(7)
                }
            },
            || {
                launches.set(launches.get() + 1);
                Ok(())
            },
            |_| true,
            Duration::from_secs(5),
            Duration::from_millis(1),
        );
        assert_eq!(r, Ok(7));
        assert_eq!(launches.get(), 1);
    }

    #[test]
    fn retry_times_out_after_launch() {
        let r: Result<(), String> = connect_with_retry(
            || Err(io::Error::from(io::ErrorKind::NotFound)),
            || Ok(()),
            |_| true,
            Duration::from_millis(30),
            Duration::from_millis(5),
        );
        assert!(r.unwrap_err().contains("did not start"));
    }

    #[test]
    fn retry_stops_on_other_errors() {
        let r: Result<(), String> = connect_with_retry(
            || Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            || Ok(()),
            |_| true,
            Duration::from_secs(5),
            Duration::from_millis(1),
        );
        assert!(r.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn session_handshake_and_requests_over_a_socket() {
        let (client, server) = UnixStream::pair().unwrap();
        // a scripted core: reads hello, answers ok + snapshot, then echoes ok for pings
        let srv = std::thread::spawn(move || {
            let mut w = server.try_clone().unwrap();
            let mut lines = BufReader::new(server).lines();
            let hello = lines.next().unwrap().unwrap();
            let v: serde_json::Value = serde_json::from_str(&hello).unwrap();
            assert_eq!(v, serde_json::json!({"t":"hello","id":1,"proto":1,"client":"ds4zima-ui/0.1"}));
            assert!(hello.starts_with(r#"{"t":"hello","id":1"#));
            writeln!(w, r#"{{"t":"ok","id":1,"proto":1,"core":"test-core"}}"#).unwrap();
            writeln!(w, r#"{{"t":"snapshot","controllers":[],"slots":[],"profiles":["Default"],"settings":{{}},"running":true}}"#).unwrap();
            let ping = lines.next().unwrap().unwrap();
            assert_eq!(ping, r#"{"t":"ping","id":2}"#);
            writeln!(w, r#"{{"t":"ok","id":2}}"#).unwrap();
        });
        let (cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        let ctx = Context::default();
        let reader = client.try_clone().unwrap();
        let t = std::thread::spawn(move || run_session(reader, client, &cmd_rx, &ev_tx, &ctx));
        cmd_tx.send(Cmd::Send(2, Req::Ping)).unwrap();
        let mut got = vec![];
        while got.len() < 3 {
            got.push(ev_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        assert!(matches!(&got[0], CoreEvent::State(ConnState::Connected { core }) if core == "test-core"));
        assert!(matches!(&got[1], CoreEvent::Msg(Event::Snapshot { running: true, .. })));
        assert!(matches!(&got[2], CoreEvent::Msg(Event::Ok { id: 2, .. })));
        srv.join().unwrap();
        // the server closed: the session ends as Closed
        assert!(matches!(t.join().unwrap(), SessionEnd::Closed));
    }

    #[cfg(unix)]
    #[test]
    fn busy_reply_is_a_failure() {
        let (client, server) = UnixStream::pair().unwrap();
        let mut w = server.try_clone().unwrap();
        writeln!(w, r#"{{"t":"busy"}}"#).unwrap();
        let (_cmd_tx, cmd_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        let ctx = Context::default();
        let reader = client.try_clone().unwrap();
        std::thread::spawn(move || run_session(reader, client, &cmd_rx, &ev_tx, &ctx));
        let e = ev_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(e, CoreEvent::State(ConnState::Failed(_))));
        drop(server);
    }
}
