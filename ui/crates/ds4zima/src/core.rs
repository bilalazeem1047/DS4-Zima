//! The connection to the core: a background thread owns the pipe (or the
//! in-process mock) and talks to the UI over `std::sync::mpsc`.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::protocol::{Event, Req, Request, CLIENT, PROTO};
use eframe::egui::Context;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
#[cfg(windows)]
use std::cell::RefCell;
#[cfg(windows)]
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long to wait for a freshly launched core to open its pipe. A core that
/// exits sooner ends the wait at once.
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);
const RETRY_EVERY: Duration = Duration::from_millis(250);
const HELLO_ID: u32 = 1;
/// Outside the ids `Core::send` hands out; nothing waits for the reply.
const SHUTDOWN_ID: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq)]
pub enum ConnState {
    /// Looking for the pipe.
    Connecting,
    /// The pipe was missing; the core was started and we are waiting for it.
    Launching,
    Connected { core: String },
    /// Gave up (or the core said it is busy); the UI offers Retry.
    Failed(String),
    /// The core was not started: the .NET 10 Desktop Runtime is missing or too old.
    NeedsRuntime,
    /// The core stopped or would not start; it is started again shortly. The
    /// text says why (empty when the user asked for the restart).
    Restarting(String),
}

pub enum CoreEvent {
    State(ConnState),
    Msg(Event),
}

pub enum Cmd {
    Send(u32, Req),
    Retry,
    /// Stop the core and start a fresh one (the refresh button).
    Restart,
    /// The app is quitting: stop the core and end the thread.
    Shutdown,
}

/// The UI's end: send requests, drain events.
pub struct Core {
    tx: Sender<Cmd>,
    pub rx: Receiver<CoreEvent>,
    next_id: u32,
    worker: Option<JoinHandle<()>>,
}

impl Core {
    pub fn from_parts(tx: Sender<Cmd>, rx: Receiver<CoreEvent>) -> Core {
        Core { tx, rx, next_id: HELLO_ID + 1, worker: None }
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

    pub fn restart(&self) {
        let _ = self.tx.send(Cmd::Restart);
    }

    /// Stops the core and waits until it has gone (bounded by `STOP_GRACE`).
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Starts the real pipe client (Windows) or the mock (anywhere).
pub fn spawn(ctx: &Context, mock: bool) -> Core {
    let (cmd_tx, cmd_rx) = channel();
    let (ev_tx, ev_rx) = channel();
    let ctx = ctx.clone();
    let worker = if mock || !cfg!(windows) {
        std::thread::spawn(move || crate::mock::run(cmd_rx, ev_tx, ctx))
    } else {
        std::thread::spawn(move || manager(cmd_rx, ev_tx, ctx))
    };
    let mut core = Core::from_parts(cmd_tx, ev_rx);
    core.worker = Some(worker);
    core
}

/// The core's apphost; no process is called DS4Windows.
pub const CORE_EXE: &str = "DS4ZimaCore.exe";

/// How long a core gets to leave after being asked, before it is terminated.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// A session this long means the core is healthy; the next failure starts the
/// delays over.
const STABLE_AFTER: Duration = Duration::from_secs(60);

/// How long to wait before restart number `attempt` (0 is the first).
pub fn backoff(attempt: u32) -> Duration {
    const SECS: [u64; 5] = [1, 2, 5, 10, 20];
    Duration::from_secs(SECS.get(attempt as usize).copied().unwrap_or(30))
}

/// What ends a wait between two cores.
#[derive(Debug, PartialEq)]
pub enum Wake {
    Elapsed,
    Retry,
    Restart,
    Shutdown,
}

/// Waits `delay` (forever when None) unless the user asks for something.
/// Requests made while there is no core are dropped.
pub fn wait_for(cmds: &Receiver<Cmd>, delay: Option<Duration>) -> Wake {
    let until = delay.map(|d| Instant::now() + d);
    loop {
        let cmd = match until {
            Some(t) => cmds.recv_timeout(t.saturating_duration_since(Instant::now())),
            None => cmds.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match cmd {
            Ok(Cmd::Retry) => return Wake::Retry,
            Ok(Cmd::Restart) => return Wake::Restart,
            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => return Wake::Shutdown,
            Ok(Cmd::Send(..)) => {}
            Err(RecvTimeoutError::Timeout) => return Wake::Elapsed,
        }
    }
}

/// Where the core lives: `DS4ZIMA_CORE_DIR`, else `../core` next to the exe.
pub fn core_dir(env: Option<String>, exe: Option<PathBuf>) -> Option<PathBuf> {
    core_dir_with(env, exe, |p| p.is_file())
}

/// Where the core lives: `DS4ZIMA_CORE_DIR` if set, else the first of
/// `core\` or `out\core\` (a source checkout) that holds DS4ZimaCore.exe,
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
            if exists(&cand.join(CORE_EXE)) {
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
    /// Another client has the core.
    Busy,
    /// The core was asked to leave so that a new one can start.
    Restart,
    /// The core was asked to leave because the app is quitting.
    Shutdown,
}

/// One connected session: hello, then requests out and events in until the
/// pipe closes. Generic over the transport so it can be tested.
pub fn run_session<R, W>(reader: R, mut writer: W, cmds: &Receiver<Cmd>, tx: &Sender<CoreEvent>, ctx: &Context) -> SessionEnd
where
    R: Read + Send + 'static,
    W: Write,
{
    // the reader ends with "was the core busy"
    let (done_tx, done_rx) = channel::<bool>();
    {
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut was_busy = false;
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
                    was_busy = true;
                    break;
                }
            }
            let _ = done_tx.send(was_busy);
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
            Ok(Cmd::Restart) => {
                let _ = write_line(&mut writer, SHUTDOWN_ID, &Req::Shutdown);
                return SessionEnd::Restart;
            }
            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                let _ = write_line(&mut writer, SHUTDOWN_ID, &Req::Shutdown);
                return SessionEnd::Shutdown;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Ok(busy) = done_rx.try_recv() {
            return if busy { SessionEnd::Busy } else { SessionEnd::Closed };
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

/// The thread that owns the core for the life of the app (Windows): it starts
/// the core, talks to it, and starts it again if it goes away.
#[cfg(windows)]
fn manager(cmds: Receiver<Cmd>, tx: Sender<CoreEvent>, ctx: Context) {
    // a core left over from an earlier run is not ours to group or clean up
    winpipe::retire_stray_core();
    let mut child: Option<winpipe::CoreProcess> = None;
    let mut attempt = 0;
    loop {
        if !emit(&tx, &ctx, ConnState::Connecting) {
            break;
        }
        let dir = core_dir(std::env::var("DS4ZIMA_CORE_DIR").ok(), std::env::current_exe().ok());
        let mut shutdown = false;
        let mut restart = false;
        let mut gone = false;
        let mut needs_runtime = false;
        // dropping the previous core's job first ends anything it left behind
        if child.as_mut().is_some_and(|c| c.exited()) {
            child = None;
        }
        // both closures below look at the core
        let cell = RefCell::new(child);
        let res = connect_with_retry(
            winpipe::open,
            || {
                let mut child = cell.borrow_mut();
                if child.is_some() {
                    return Ok(()); // still starting up
                }
                if dir.as_deref().is_some_and(crate::runtime::missing) {
                    needs_runtime = true;
                    return Err(io::ErrorKind::Unsupported.into());
                }
                *child = Some(winpipe::launch(dir.as_deref())?);
                Ok(())
            },
            |launched| {
                if launched {
                    let _ = emit(&tx, &ctx, ConnState::Launching);
                }
                // drop requests made while there is no core
                while let Ok(c) = cmds.try_recv() {
                    shutdown |= matches!(c, Cmd::Shutdown);
                    restart |= matches!(c, Cmd::Restart);
                }
                gone = cell.borrow_mut().as_mut().is_some_and(|c| c.exited());
                !shutdown && !restart && !gone
            },
            LAUNCH_TIMEOUT,
            RETRY_EVERY,
        );
        child = cell.into_inner();
        if shutdown {
            break;
        }
        if restart {
            winpipe::stop(child.take());
            attempt = 0;
            continue;
        }
        // what to show while waiting, and how long to wait (None: until Retry)
        let (state, delay) = match res {
            Ok(file) => {
                let file = Arc::new(file);
                let since = Instant::now();
                match run_session(winpipe::PipeReader(file.clone()), &*file, &cmds, &tx, &ctx) {
                    SessionEnd::Shutdown => break,
                    SessionEnd::Restart => {
                        winpipe::stop(child.take());
                        attempt = 0;
                        if !emit(&tx, &ctx, ConnState::Restarting(String::new())) {
                            break;
                        }
                        continue;
                    }
                    // leave the message up until Retry
                    SessionEnd::Busy => (None, None),
                    SessionEnd::Closed => {
                        if since.elapsed() >= STABLE_AFTER {
                            attempt = 0;
                        }
                        (Some(ConnState::Restarting("The core stopped unexpectedly.".into())), Some(backoff(attempt)))
                    }
                }
            }
            Err(_) if needs_runtime => (Some(ConnState::NeedsRuntime), None),
            Err(msg) => {
                let why = if gone { "The core exited while starting.".into() } else { msg };
                (Some(ConnState::Restarting(why)), Some(backoff(attempt)))
            }
        };
        if let Some(state) = state {
            winpipe::stop(child.take());
            if !emit(&tx, &ctx, state) {
                break;
            }
        }
        match wait_for(&cmds, delay) {
            Wake::Elapsed => attempt += 1,
            Wake::Retry | Wake::Restart => attempt = 0,
            Wake::Shutdown => break,
        }
    }
    winpipe::stop(child.take());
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
    use std::process::Child;

    type Handle = *mut core::ffi::c_void;

    extern "system" {
        fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const core::ffi::c_void, size: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn GetNamedPipeServerProcessId(pipe: Handle, pid: *mut u32) -> i32;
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

    /// A core started by this app, with the job object that holds it and
    /// everything it starts (VIIPER, the audio helper). The job closes when
    /// this is dropped or when DS4Zima ends in any way, ending them all.
    pub struct CoreProcess {
        child: Child,
        _job: Job,
    }

    impl CoreProcess {
        pub fn exited(&mut self) -> bool {
            !matches!(self.child.try_wait(), Ok(None))
        }
    }

    pub fn launch(dir: Option<&Path>) -> io::Result<CoreProcess> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = dir.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "DS4ZimaCore.exe not found in core\\ or out\\core\\ near DS4Zima.exe; set DS4ZIMA_CORE_DIR",
            )
        })?;
        let job = Job::kill_on_close()?;
        let mut child = std::process::Command::new(dir.join(CORE_EXE))
            .args(["--headless", "--exit-with-ui"])
            .current_dir(dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        // the .NET host is still loading, so it has started nothing yet
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            return Err(e);
        }
        Ok(CoreProcess { child, _job: job })
    }

    /// Waits for a core that was asked to leave, terminating it after
    /// `STOP_GRACE`; closing the job then ends whatever it left running.
    pub fn stop(core: Option<CoreProcess>) {
        let Some(mut core) = core else { return };
        let until = Instant::now() + STOP_GRACE;
        while !core.exited() {
            if Instant::now() >= until {
                let _ = core.child.kill();
                let _ = core.child.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Asks a core this app did not start to leave, and waits for it.
    pub fn retire_stray_core() {
        let Ok(mut pipe) = open() else { return };
        let mut pid = 0u32;
        // SAFETY: the pipe handle is open and `pid` is a valid out-pointer.
        if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0 {
            return;
        }
        const SYNCHRONIZE: u32 = 0x0010_0000;
        // SAFETY: plain FFI; the handle is closed below.
        let process = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        let hello = Req::Hello { proto: PROTO, client: CLIENT.into() };
        let _ = write_line(&mut pipe, HELLO_ID, &hello);
        let _ = write_line(&mut pipe, SHUTDOWN_ID, &Req::Shutdown);
        // closing also starts an older --exit-with-ui core's own countdown
        drop(pipe);
        if !process.is_null() {
            // SAFETY: `process` is a live handle with SYNCHRONIZE access.
            unsafe {
                WaitForSingleObject(process, STOP_GRACE.as_millis() as u32);
                CloseHandle(process);
            }
        }
    }

    struct Job(*mut core::ffi::c_void);

    impl Job {
        fn kill_on_close() -> io::Result<Job> {
            // JOBOBJECT_EXTENDED_LIMIT_INFORMATION; only the limit flags are set.
            // No breakaway flag, so nothing the core starts can leave the job.
            #[repr(C)]
            #[derive(Default)]
            struct Limits {
                per_process_time: i64,
                per_job_time: i64,
                limit_flags: u32,
                min_working_set: usize,
                max_working_set: usize,
                active_processes: u32,
                affinity: usize,
                priority_class: u32,
                scheduling_class: u32,
                io_counters: [u64; 6],
                process_memory: usize,
                job_memory: usize,
                peak_process_memory: usize,
                peak_job_memory: usize,
            }
            const EXTENDED_LIMIT_INFORMATION: i32 = 9;
            const KILL_ON_JOB_CLOSE: u32 = 0x2000;
            // SAFETY: no attributes and no name.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Job(handle);
            let limits = Limits { limit_flags: KILL_ON_JOB_CLOSE, ..Default::default() };
            // SAFETY: `limits` has the layout of the class named and its size.
            let ok = unsafe {
                SetInformationJobObject(job.0, EXTENDED_LIMIT_INFORMATION, (&limits as *const Limits).cast(), std::mem::size_of::<Limits>() as u32)
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        fn assign(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are open.
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is owned by this value and closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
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
            p == Path::new("/a/b/core/DS4ZimaCore.exe")
        });
        assert_eq!(d, Some(PathBuf::from("/a/b/core")));
        // source checkout: ui/target/release/DS4Zima.exe -> out/core
        let d = core_dir_with(None, Some(PathBuf::from("/s/ui/target/release/DS4Zima.exe")), |p| {
            p == Path::new("/s/out/core/DS4ZimaCore.exe")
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

    #[test]
    fn restart_delays_grow_to_thirty_seconds() {
        let secs: Vec<u64> = (0..8).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(secs, [1, 2, 5, 10, 20, 30, 30, 30]);
    }

    #[test]
    fn waiting_ends_on_the_delay_or_a_command_and_drops_requests() {
        let (tx, rx) = channel();
        assert_eq!(wait_for(&rx, Some(Duration::from_millis(5))), Wake::Elapsed);
        tx.send(Cmd::Send(2, Req::Ping)).unwrap();
        tx.send(Cmd::Restart).unwrap();
        assert_eq!(wait_for(&rx, None), Wake::Restart);
        tx.send(Cmd::Retry).unwrap();
        assert_eq!(wait_for(&rx, Some(Duration::from_secs(5))), Wake::Retry);
        drop(tx);
        assert_eq!(wait_for(&rx, None), Wake::Shutdown);
    }

    #[cfg(unix)]
    #[test]
    fn quitting_and_restarting_ask_the_core_to_leave() {
        for (cmd, restart) in [(Cmd::Shutdown, false), (Cmd::Restart, true)] {
            let (client, server) = UnixStream::pair().unwrap();
            let (cmd_tx, cmd_rx) = channel();
            let (ev_tx, _ev_rx) = channel();
            cmd_tx.send(cmd).unwrap();
            let reader = client.try_clone().unwrap();
            let end = run_session(reader, client, &cmd_rx, &ev_tx, &Context::default());
            assert_eq!(matches!(end, SessionEnd::Restart), restart);
            assert_eq!(matches!(end, SessionEnd::Shutdown), !restart);
            let lines: Vec<String> = BufReader::new(server).lines().take(2).map(Result::unwrap).collect();
            assert_eq!(lines[1], r#"{"t":"shutdown","id":4294967295}"#);
        }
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
