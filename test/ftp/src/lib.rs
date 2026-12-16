//! Both ends of an FTP retrieval (RFC 959), over IPv4 or IPv6, that the
//! client aborts partway, run in one program by four copies of expectb,
//! each on a thread of its own with a connection of its own: the server's
//! control and data connections, and the client's. The scripts are in
//! examples/ftp.
//!
//! The copies signal one another through two functions this program gives
//! them, over one table of events that a mutex guards:
//!
//! - `call signal(event);` sets an event, waking any copy waiting for it;
//! - `call wait(event, seconds)` gives true as soon as the event is set,
//!   or false if the seconds pass first.
//!
//! The events are fixed when the program starts, so signalling allocates
//! nothing while the scripts run. When a copy's run ends, the program
//! closes its connection and sets its `_done` event; if it failed, every
//! wait fails at once, so the others don't wait out their time.

use libexpectb::functions::{Arg, ArgKind, Functions};
use libexpectb::parse::{compile_with, CompileOptions};
use libexpectb::value::Value;
use libexpectb::{Expectb, RunOptions};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The events, by the words scripts name them by
pub const EVENTS: [&str; 8] = [
    "passive",
    "retr",
    "pieces_read",
    "aborted",
    "server_control_done",
    "server_data_done",
    "client_control_done",
    "client_data_done",
];

/// The index in EVENTS of `passive`, which the program itself waits for
const PASSIVE: usize = 0;

/// How long the program waits for a connection to be made
const CONNECT_TIME: Duration = Duration::from_secs(10);

/// One of the four copies of expectb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Copy {
    /// The server's end of the control connection
    ServerControl,
    /// The server's end of the data connection
    ServerData,
    /// The client's end of the control connection
    ClientControl,
    /// The client's end of the data connection
    ClientData,
}

/// The four copies, in the order their results are reported
pub const COPIES: [Copy; 4] = [
    Copy::ServerControl,
    Copy::ServerData,
    Copy::ClientControl,
    Copy::ClientData,
];

impl Copy {
    /// Give the copy's name, which its script's file and its `_done`
    /// event are named after.
    ///
    /// # Returns
    ///
    /// The name, as "server_control".
    pub fn name(self) -> &'static str {
        match self {
            Copy::ServerControl => "server_control",
            Copy::ServerData => "server_data",
            Copy::ClientControl => "client_control",
            Copy::ClientData => "client_data",
        }
    }

    /// Give the name of the copy's script in examples/ftp.
    ///
    /// # Returns
    ///
    /// The file's name, as "server-control.expectb".
    pub fn script(self) -> &'static str {
        match self {
            Copy::ServerControl => "server-control.expectb",
            Copy::ServerData => "server-data.expectb",
            Copy::ClientControl => "client-control.expectb",
            Copy::ClientData => "client-data.expectb",
        }
    }

    /// Give the index in EVENTS of the event set when the copy's run
    /// ends.
    ///
    /// # Returns
    ///
    /// The index.
    fn done(self) -> usize {
        4 + self as usize
    }
}

/// What the copies share, under the mutex.
struct State {
    /// Whether each event in EVENTS has been set
    set: [bool; EVENTS.len()],
    /// The first copy whose run failed, if one has
    failed: Option<Copy>,
}

/// The table of events the copies signal one another with: its state,
/// under a mutex, and a condition variable that wakes waiters whenever
/// the state changes. It is Send and Sync, and shared through an Arc.
pub struct Events {
    /// The events, and whether a copy failed
    state: Mutex<State>,
    /// Notified whenever the state changes
    changed: Condvar,
}

impl Events {
    /// Make a table with no event set.
    ///
    /// # Returns
    ///
    /// The table.
    pub fn new() -> Events {
        Events {
            state: Mutex::new(State {
                set: [false; EVENTS.len()],
                failed: None,
            }),
            changed: Condvar::new(),
        }
    }

    /// Lock the state. A thread that panicked while holding the lock
    /// can't have left it half changed, as each change is one store, so
    /// a poisoned lock is used as it is.
    ///
    /// # Returns
    ///
    /// The locked state.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Set an event, waking whatever waits for it.
    ///
    /// # Arguments
    ///
    /// * `event` - Its index in EVENTS
    pub fn signal(&self, event: usize) {
        self.lock().set[event] = true;
        self.changed.notify_all();
    }

    /// Wait for an event to be set.
    ///
    /// # Arguments
    ///
    /// * `event`   - Its index in EVENTS
    /// * `timeout` - How long to wait at most
    ///
    /// # Returns
    ///
    /// True if it was set, false if the time ran out first.
    ///
    /// # Errors
    ///
    /// Returns a message if a copy failed, which ends the wait at once.
    pub fn wait(
        &self,
        event: usize,
        timeout: Duration,
    ) -> Result<bool, String> {
        let deadline = Instant::now() + timeout;
        let mut state = self.lock();
        loop {
            if let Some(copy) = state.failed {
                return Err(format!("{} failed", copy.name()));
            }
            if state.set[event] {
                return Ok(true);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(false);
            }
            state = self
                .changed
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Note that a copy's run has ended, setting its `_done` event, and,
    /// if it failed, failing every wait.
    ///
    /// # Arguments
    ///
    /// * `copy`   - The copy
    /// * `failed` - True if its run failed
    fn ended(&self, copy: Copy, failed: bool) {
        let mut state = self.lock();
        state.set[copy.done()] = true;
        if failed && state.failed.is_none() {
            state.failed = Some(copy);
        }
        drop(state);
        self.changed.notify_all();
    }
}

impl Default for Events {
    fn default() -> Events {
        Events::new()
    }
}

/// Find an event by the word a script names it by.
///
/// # Arguments
///
/// * `arg` - The argument naming it
///
/// # Returns
///
/// Its index in EVENTS.
///
/// # Errors
///
/// Returns a message if it isn't an event.
fn event(arg: &Arg) -> Result<usize, String> {
    let word = arg.word().unwrap_or("");
    EVENTS
        .iter()
        .position(|e| *e == word)
        .ok_or_else(|| format!("\"{}\" isn't an event", word))
}

/// Give a number of seconds as a duration.
///
/// # Arguments
///
/// * `arg` - The argument giving them
///
/// # Returns
///
/// The duration.
///
/// # Errors
///
/// Returns a message if it isn't a number of seconds, none or more.
fn seconds(arg: &Arg) -> Result<Duration, String> {
    let n = match arg.value() {
        Some(Value::Num(n)) => n.as_f64()?,
        Some(Value::Number(n)) => *n,
        _ => return Err("the seconds to wait are a number".to_string()),
    };
    Duration::try_from_secs_f64(n)
        .map_err(|_| format!("{} isn't a number of seconds to wait", n))
}

/// Make the table of functions a copy's script is compiled and run with:
/// the built-in ones, and signal and wait over the shared events.
///
/// # Arguments
///
/// * `events` - The events
///
/// # Returns
///
/// The table.
pub fn functions(events: &Arc<Events>) -> Functions {
    let mut functions = Functions::builtin();
    let signaller = Arc::clone(events);
    functions
        .add(
            "signal",
            vec![ArgKind::Word],
            1,
            Some(0),
            Box::new(move |_, args, _| {
                signaller.signal(event(&args[0])?);
                Ok(())
            }),
        )
        .expect("internal error: signal");
    let waiter = Arc::clone(events);
    functions
        .add_bool(
            "wait",
            vec![ArgKind::Word, ArgKind::Value],
            2,
            Box::new(move |_, args| {
                waiter.wait(event(&args[0])?, seconds(&args[1])?)
            }),
        )
        .expect("internal error: wait");
    functions
}

/// Give expectb's examples/ftp directory, where the scripts are.
///
/// # Returns
///
/// The directory.
pub fn scripts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/ftp")
}

/// Run a copy's script on its connection, then close the connection and
/// note that the run ended.
///
/// # Arguments
///
/// * `copy`       - The copy
/// * `cmds`       - Its compiled script
/// * `connection` - Its connection, or a message saying why it couldn't
///                  be made
/// * `events`     - The events
///
/// # Returns
///
/// Ok if the script succeeded.
///
/// # Errors
///
/// Returns a message, naming the copy, if it didn't.
fn run_copy(
    copy: Copy,
    cmds: libexpectb::cmd::Cmds,
    connection: Result<TcpStream, String>,
    events: &Arc<Events>,
) -> Result<(), String> {
    let run = || -> Result<(), String> {
        let connection = connection?;
        let fd = connection.as_raw_fd().to_string();
        let io =
            libexpectb::io::open("fd", &[&fd]).map_err(|e| e.to_string())?;
        drop(connection);
        let options = RunOptions {
            log_user: false,
            ..RunOptions::default()
        };
        let mut expectb =
            Expectb::new(io, cmds, &options).map_err(|e| e.to_string())?;
        expectb.set_functions(functions(events));
        let ending = expectb.execute().map_err(|e| e.to_string())?;
        // Dropping the run closes its connection, before the end is noted
        drop(expectb);
        match ending.success() {
            true => Ok(()),
            false => Err("its script exited with failure".to_string()),
        }
    };
    let result = run();
    events.ended(copy, result.is_err());
    result.map_err(|e| format!("{}: {}", copy.name(), e))
}

/// Accept a connection, waiting at most a given time, asleep in poll()
/// until one comes.
///
/// # Arguments
///
/// * `listener` - Where it is made
/// * `within`   - The longest to wait
///
/// # Returns
///
/// The connection, blocking.
///
/// # Errors
///
/// Returns a message if none is made in time, or accepting fails.
fn accept(
    listener: &TcpListener,
    within: Duration,
) -> Result<TcpStream, String> {
    use nix::errno::Errno;
    use nix::poll::{poll, PollFd, PollFlags};
    let deadline = Instant::now() + within;
    // Non-blocking, so that a connection that goes between poll() saying
    // one is there and accept() taking it sends this back to poll()
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    loop {
        match listener.accept() {
            Ok((connection, _)) => {
                connection
                    .set_nonblocking(false)
                    .map_err(|e| e.to_string())?;
                return Ok(connection);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e.to_string()),
        }
        // Rounded up, so as not to give up before the deadline
        let left = deadline.saturating_duration_since(Instant::now());
        let ms = left.as_nanos().div_ceil(1_000_000);
        let ms = ms.min(i32::MAX as u128) as i32;
        let mut fds = [PollFd::new(listener.as_raw_fd(), PollFlags::POLLIN)];
        match poll(&mut fds, ms) {
            Ok(0) => return Err("no connection was made".to_string()),
            Ok(_) | Err(Errno::EINTR) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Give the 229 reply to EPSV (RFC 2428), naming the port the data
/// connection is made to. It is on the control connection's address, so
/// the reply is the same for IPv4 and IPv6, where PASV's has room for an
/// IPv4 address only.
///
/// # Arguments
///
/// * `port` - The port the server listens for it on
///
/// # Returns
///
/// The reply, with its CR LF.
fn epsv_reply(port: u16) -> String {
    format!("229 Entering Extended Passive Mode (|||{}|)\r\n", port)
}

/// Run both ends of the FTP retrieval, the server's copies and the
/// client's, over connections on this host.
///
/// # Arguments
///
/// * `dir` - The directory holding the four scripts
/// * `ip`  - The address to use, such as 127.0.0.1 or ::1
///
/// # Returns
///
/// Ok if every copy's script succeeded.
///
/// # Errors
///
/// Returns a message naming each copy that failed, and why.
pub fn run(dir: &Path, ip: IpAddr) -> Result<(), String> {
    let events = Arc::new(Events::new());
    let control = TcpListener::bind((ip, 0)).map_err(|e| e.to_string())?;
    let data = TcpListener::bind((ip, 0)).map_err(|e| e.to_string())?;
    let data_addr = data.local_addr().map_err(|e| e.to_string())?;
    let epsv = epsv_reply(data_addr.port());
    // Each copy's script, compiled with the functions it may call; the
    // server's control copy is given the 229 reply as $epsv
    let mut compiled = Vec::new();
    for copy in COPIES {
        let path = dir.join(copy.script());
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("{}: {}", path.display(), e))?;
        let variables = match copy {
            Copy::ServerControl => {
                vec![("epsv", Value::Bytes(epsv.clone().into_bytes()))]
            }
            _ => Vec::new(),
        };
        let script = compile_with(
            &text,
            &CompileOptions::default(),
            &functions(&events),
            &variables,
        )
        .map_err(|e| format!("{}: {}", copy.script(), e))?;
        compiled.push(script.cmds);
    }
    let control_addr = control.local_addr().map_err(|e| e.to_string())?;
    let client_control =
        TcpStream::connect(control_addr).map_err(|e| e.to_string())?;
    let server_control = accept(&control, CONNECT_TIME)?;
    let mut connections = [
        Some(Ok(server_control)),
        None,
        Some(Ok(client_control)),
        None,
    ];
    let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let threads: Vec<_> = COPIES
            .into_iter()
            .zip(compiled)
            .zip(connections.iter_mut())
            .map(|((copy, cmds), connection)| {
                let connection = connection.take();
                let (events, data) = (&events, &data);
                scope.spawn(move || {
                    // The data connection is made once the server has
                    // answered EPSV, which the client's control copy
                    // signals
                    let connection = match (copy, connection) {
                        (_, Some(c)) => c,
                        (Copy::ServerData, None) => accept(data, CONNECT_TIME),
                        (_, None) => match events.wait(PASSIVE, CONNECT_TIME) {
                            Ok(true) => TcpStream::connect(data_addr)
                                .map_err(|e| e.to_string()),
                            Ok(false) => Err("no EPSV reply came".to_string()),
                            Err(e) => Err(e),
                        },
                    };
                    run_copy(copy, cmds, connection, events)
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().unwrap_or_else(|_| Err("panicked".to_string())))
            .collect()
    });
    let failures: Vec<String> =
        results.into_iter().filter_map(Result::err).collect();
    match failures.is_empty() {
        true => Ok(()),
        false => Err(failures.join("; ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts what each thread allocates, as the program does
    #[global_allocator]
    static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;

    #[test]
    fn accept_gives_up_at_its_time() {
        // With no connection made, accept waits its time out, and no
        // less, then says so
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let within = Duration::from_millis(100);
        let start = Instant::now();
        let got = accept(&listener, within);
        assert_eq!(got.err().as_deref(), Some("no connection was made"));
        assert!(start.elapsed() >= within);
    }

    #[test]
    fn accept_takes_a_connection_made_while_it_waits() {
        // A connection made after accept began waiting wakes it, and the
        // connection it gives blocks
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || TcpStream::connect(addr));
        let connection = accept(&listener, CONNECT_TIME).unwrap();
        // Kept open, so that the read below doesn't meet its end
        let _client = client.join().unwrap().unwrap();
        let mut byte = [0u8; 1];
        connection
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let read = std::io::Read::read(&mut &connection, &mut byte);
        assert_eq!(
            read.unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "a blocking read times out, where a non-blocking one wouldn't wait"
        );
    }

    /// Run the exchange, and check that the client aborted it partway.
    ///
    /// # Arguments
    ///
    /// * `ip` - The address to use
    fn aborted_retrieval(ip: &str) {
        // The whole exchange succeeds, the server sending until the
        // client aborts
        let started = Instant::now();
        run(&scripts(), ip.parse().unwrap()).unwrap();
        // Three pieces come a second apart before the abort, and the
        // abort ends the sending at once rather than at the next piece
        let took = started.elapsed();
        assert!(took >= Duration::from_secs(2), "{:?}", took);
        assert!(took < Duration::from_secs(8), "{:?}", took);
    }

    #[test]
    fn test_aborted_retrieval_v4() {
        aborted_retrieval("127.0.0.1");
    }

    #[test]
    fn test_aborted_retrieval_v6() {
        // Where there is any IPv6
        if TcpListener::bind("[::1]:0").is_ok() {
            aborted_retrieval("::1");
        }
    }

    #[test]
    fn test_events() {
        // A wait gives true for a set event and false when its time runs
        // out, and every wait fails once a copy has failed
        let events = Events::new();
        assert_eq!(events.wait(1, Duration::from_millis(10)), Ok(false));
        events.signal(1);
        assert_eq!(events.wait(1, Duration::from_millis(10)), Ok(true));
        events.ended(Copy::ServerData, true);
        assert!(events.wait(1, Duration::from_millis(10)).is_err());
        assert_eq!(EVENTS[Copy::ServerData.done()], "server_data_done");
        assert_eq!(EVENTS[Copy::ClientData.done()], "client_data_done");
        assert_eq!(EVENTS[PASSIVE], "passive");
    }

    #[test]
    fn test_epsv_reply() {
        assert_eq!(
            epsv_reply(50000),
            "229 Entering Extended Passive Mode (|||50000|)\r\n"
        );
    }
}
