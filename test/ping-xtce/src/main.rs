//! Ping a host with examples/ping-xtce's expectb scripts, which build and
//! read their ICMP messages with XTCE, as ping(8) does.
//!
//! ```text
//! ping-xtce [-c count] v4|v6 host
//! ```
//!
//! The scripts name the XTCE of examples/ping/icmp.xtce: they pack each
//! request as `${/ICMP/V4/EchoRequest}` and unpack each reply as
//! `${/ICMP/V4/EchoReply}`, or the same in `/ICMP/V6`, and read and set
//! its fields as `${/ICMP/SequenceNumber}` and the like. libexpectb
//! doesn't read XTCE itself: it takes an [`Xtce`], which this program
//! makes with libexpectb-xtce, from tcs-xtce's run-time codec.
//!
//! It opens an ICMP or ICMPv6 socket, on Linux an unprivileged "ping"
//! socket, connects it to the host, and runs pingv4.expectb or
//! pingv6.expectb with the socket as its I/O object. It pings until it is
//! stopped, or `-c` times. examples/ping's own scripts, which test/ping
//! runs, write the same messages with typed values instead.

use libexpectb::expr::Num;
use libexpectb::functions::Functions;
use libexpectb::parse::{compile_with_xtce, CompileOptions};
use libexpectb::value::Value;
use libexpectb::{Expectb, RunOptions};
use libexpectb_xtce::{Codec, XtceDoc};
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;

/// Count every allocation, so that the run is checked, as expectb's
/// default, --mem-alloc=parsing-only, checks it
#[global_allocator]
static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;

/// The status ping(8) exits with when it can't ping at all
const TROUBLE: i32 = 2;

/// Which ICMP an echo is in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Family {
    /// ICMP, over IPv4
    V4,
    /// ICMPv6, over IPv6
    V6,
}

impl Family {
    /// Give the name the family has on the command line, in the XTCE and
    /// in the script's name.
    ///
    /// # Returns
    ///
    /// "v4" or "v6".
    fn word(self) -> &'static str {
        match self {
            Family::V4 => "v4",
            Family::V6 => "v6",
        }
    }
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
struct Args {
    /// Which ICMP to ping with
    family: Family,
    /// The host, as it was named
    host: String,
    /// How many requests to send, or None to send them until stopped
    count: Option<u64>,
}

/// Parse the command line.
///
/// # Arguments
///
/// * `args` - The arguments, without the program's name
///
/// # Returns
///
/// What they ask for.
///
/// # Errors
///
/// Returns a message saying what is wrong.
fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut count = None;
    let mut words = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-c" => {
                let n = args.get(i + 1).ok_or("-c needs a count")?;
                count = Some(
                    n.parse::<u64>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| format!("bad count \"{}\"", n))?,
                );
                i += 1;
            }
            word => words.push(word.to_string()),
        }
        i += 1;
    }
    let [family, host] = words.as_slice() else {
        return Err("usage: ping-xtce [-c count] v4|v6 host".to_string());
    };
    let family = match family.as_str() {
        "v4" => Family::V4,
        "v6" => Family::V6,
        other => return Err(format!("\"{}\" isn't v4 or v6", other)),
    };
    Ok(Args {
        family,
        host: host.clone(),
        count,
    })
}

/// Open an ICMP socket and connect it to a host, so that each write sends
/// one message to it and each read gives one reply from it.
///
/// # Arguments
///
/// * `family` - Which ICMP
/// * `host`   - The host
///
/// # Returns
///
/// The socket.
///
/// # Errors
///
/// Returns a message if the host has no address of the family, or the
/// socket can't be opened or connected.
fn open_socket(family: Family, host: &str) -> Result<OwnedFd, String> {
    let addr = (host, 0)
        .to_socket_addrs()
        .map_err(|e| format!("{}: {}", host, e))?
        .find(|a| a.is_ipv6() == (family == Family::V6))
        .ok_or_else(|| format!("{} has no {} address", host, family.word()))?;
    let (domain, protocol) = match family {
        Family::V4 => (libc::AF_INET, libc::IPPROTO_ICMP),
        Family::V6 => (libc::AF_INET6, libc::IPPROTO_ICMPV6),
    };
    // SAFETY: socket() takes no pointers, and its result is checked
    let fd = unsafe {
        libc::socket(domain, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, protocol)
    };
    if fd < 0 {
        let e = std::io::Error::last_os_error();
        return Err(match e.raw_os_error() {
            Some(libc::EACCES) | Some(libc::EPERM) => format!(
                "can't open an ICMP socket: {}; the group must be in \
                 net.ipv4.ping_group_range",
                e
            ),
            _ => format!("can't open an ICMP socket: {}", e),
        });
    }
    // SAFETY: fd is a socket just opened, which nothing else owns
    let socket = unsafe { OwnedFd::from_raw_fd(fd) };
    let result = match addr {
        SocketAddr::V4(a) => {
            // SAFETY: sockaddr_in is plain data, all zeros a valid value
            let mut sa: libc::sockaddr_in = unsafe { std::mem::zeroed() };
            sa.sin_family = libc::AF_INET as libc::sa_family_t;
            sa.sin_addr.s_addr = u32::from_ne_bytes(a.ip().octets());
            // SAFETY: sa lives across the call, and its size is given
            unsafe {
                libc::connect(
                    fd,
                    &sa as *const _ as *const libc::sockaddr,
                    std::mem::size_of_val(&sa) as libc::socklen_t,
                )
            }
        }
        SocketAddr::V6(a) => {
            // SAFETY: sockaddr_in6 is plain data, all zeros a valid value
            let mut sa: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            sa.sin6_addr.s6_addr = a.ip().octets();
            sa.sin6_scope_id = a.scope_id();
            // SAFETY: sa lives across the call, and its size is given
            unsafe {
                libc::connect(
                    fd,
                    &sa as *const _ as *const libc::sockaddr,
                    std::mem::size_of_val(&sa) as libc::socklen_t,
                )
            }
        }
    };
    if result < 0 {
        return Err(format!(
            "can't connect to {}: {}",
            host,
            std::io::Error::last_os_error()
        ));
    }
    Ok(socket)
}

/// Give the directory examples/ping-xtce is in.
///
/// # Returns
///
/// The directory.
fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// Compile one of the scripts, with the XTCE it names, for a host.
///
/// # Arguments
///
/// * `family` - Which ICMP: which script
/// * `host`   - The host, to print
/// * `count`  - How many requests to send, or None for no limit
///
/// # Returns
///
/// The compiled script, and the XTCE to run it with.
///
/// # Errors
///
/// Returns a message if a file can't be read, or the script doesn't
/// compile.
fn compile(
    family: Family,
    host: &str,
    count: Option<u64>,
) -> Result<(libexpectb::cmd::Cmds, Codec), String> {
    let dir = examples();
    let read = |name: &str| {
        std::fs::read(dir.join(name))
            .map_err(|e| format!("{}: {}", dir.join(name).display(), e))
    };
    let codec = XtceDoc::read(&read("ping/icmp.xtce")?)?.codec();
    let name = format!("ping-xtce/ping{}.expectb", family.word());
    let script = String::from_utf8(read(&name)?)
        .map_err(|_| format!("{} isn't UTF-8", name))?;
    let count = match count {
        Some(n) => Value::Num(
            Num::int(n as i128)
                .settle()
                .map_err(|m| format!("-c: {}", m))?,
        ),
        None => Value::NoneValue,
    };
    let vars = [
        ("host", Value::Bytes(host.as_bytes().to_vec())),
        ("count", count),
    ];
    let compiled = compile_with_xtce(
        &script,
        &CompileOptions::default(),
        &Functions::builtin(),
        &vars,
        Some(&codec),
    )
    .map_err(|e| format!("{}: {}", name, e))?;
    Ok((compiled.cmds, codec))
}

/// Ping, as the command line asks.
///
/// # Arguments
///
/// * `args` - What the command line asks for
///
/// # Returns
///
/// True if a reply came, as ping(8) succeeds.
///
/// # Errors
///
/// Returns a message if it can't ping at all.
fn ping(args: &Args) -> Result<bool, String> {
    let (cmds, codec) = compile(args.family, &args.host, args.count)?;
    let socket = open_socket(args.family, &args.host)?;
    let fd = socket.as_raw_fd().to_string();
    let io = libexpectb::io::open("fd", &[&fd]).map_err(|e| e.to_string())?;
    drop(socket);
    let options = RunOptions {
        log_user: false,
        ..RunOptions::default()
    };
    let mut expectb =
        Expectb::new(io, cmds, &options).map_err(|e| e.to_string())?;
    expectb.set_xtce(Box::new(codec));
    let ending = expectb.execute().map_err(|e| e.to_string())?;
    Ok(ending.success())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match parse_args(&args).and_then(|a| ping(&a)) {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            eprintln!("ping-xtce: {}", message);
            TROUBLE
        }
    };
    std::process::exit(status);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of a test's own, under the system's temporary
    /// directory, removed when it is dropped, so that a test that fails
    /// leaves nothing behind.
    struct TestDir {
        /// The directory
        path: std::path::PathBuf,
    }

    impl TestDir {
        /// Make an empty directory for a test, removing any a test that
        /// ran before with the same name left.
        ///
        /// # Arguments
        ///
        /// * `name` - The directory's name, unique to the test
        ///
        /// # Returns
        ///
        /// The directory.
        fn new(name: String) -> TestDir {
            let path = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TestDir { path }
        }
    }

    // A test's directory is used as the path it is
    impl std::ops::Deref for TestDir {
        type Target = std::path::Path;

        fn deref(&self) -> &std::path::Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn test_scripts_compile() {
        for family in [Family::V4, Family::V6] {
            if let Err(e) = compile(family, "h", None) {
                panic!("{}", e);
            }
        }
    }

    #[test]
    fn test_scripts_match_replies() {
        // Each script, run on two replies read from a file, packs the
        // requests the XTCE describes, the codec filling in their Type and
        // Code, and unpacks the replies, whatever their Checksum and
        // Identifier; this checks ICMPv6 too where there is no IPv6
        let dir =
            TestDir::new(format!("expectb-ping-xtce-{}", std::process::id()));
        for (family, request, reply) in
            [(Family::V4, 8u8, 0u8), (Family::V6, 128, 129)]
        {
            // Each request's Data is its sequence number, eight times over
            let (mut replies, mut requests) = (Vec::new(), Vec::new());
            for seq in [1u8, 2] {
                let data = [0, seq].repeat(8);
                replies.extend([reply, 0, 0xab, 0xcd, 0x12, 0x34, 0, seq]);
                replies.extend(&data);
                requests.extend([request, 0, 0, 0, 0, 0, 0, seq]);
                requests.extend(&data);
            }
            let (input, output) = (dir.join("in"), dir.join("out"));
            std::fs::write(&input, &replies).unwrap();
            let (cmds, codec) = compile(family, "h", Some(2)).unwrap();
            let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
            let io = libexpectb::io::open("file", &[i, o]).unwrap();
            let mut expectb =
                Expectb::new(io, cmds, &RunOptions::default()).unwrap();
            expectb.set_xtce(Box::new(codec));
            let ending = expectb.execute().unwrap();
            assert!(ending.success(), "{:?}: {:?}", family, ending);
            drop(expectb);
            assert_eq!(std::fs::read(&output).unwrap(), requests);
        }
    }

    /// Run the IPv4 script on replies read from a file.
    ///
    /// # Arguments
    ///
    /// * `replies` - The replies
    ///
    /// # Returns
    ///
    /// True if the script succeeded: if a reply came as it should.
    fn run_on(replies: &[u8], name: &str) -> bool {
        let dir = TestDir::new(format!(
            "expectb-ping-xtce-{}-{}",
            name,
            std::process::id()
        ));
        let (input, output) = (dir.join("in"), dir.join("out"));
        std::fs::write(&input, replies).unwrap();
        let (cmds, codec) = compile(Family::V4, "h", Some(1)).unwrap();
        let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
        let io = libexpectb::io::open("file", &[i, o]).unwrap();
        let mut expectb =
            Expectb::new(io, cmds, &RunOptions::default()).unwrap();
        expectb.set_xtce(Box::new(codec));
        let ending = expectb.execute().unwrap();
        drop(expectb);
        ending.success()
    }

    #[test]
    fn test_bad_replies_are_caught() {
        let data = [0u8, 1].repeat(8);
        let reply = |ty: u8, seq: u8, data: &[u8]| {
            let mut m = vec![ty, 0, 0xab, 0xcd, 0x12, 0x34, 0, seq];
            m.extend(data);
            m
        };
        // The reply as it should be
        assert!(run_on(&reply(0, 1, &data), "good"));
        // Its payload changed
        let mut changed = data.clone();
        changed[5] ^= 0x40;
        assert!(!run_on(&reply(0, 1, &changed), "changed"));
        // A reply to another request
        assert!(!run_on(&reply(0, 9, &data), "late"));
        // Not an echo reply: a request, as the XTCE's Type tells
        assert!(!run_on(&reply(8, 1, &data), "request"));
    }

    /// Ping a loopback address twice, if this system lets an unprivileged
    /// user open an ICMP socket and has the address.
    fn ping_loopback(family: Family, host: &str) {
        if let Err(e) = open_socket(family, host) {
            eprintln!("skipped: {}", e);
            return;
        }
        let args = Args {
            family,
            host: host.to_string(),
            count: Some(2),
        };
        assert_eq!(ping(&args), Ok(true));
    }

    #[test]
    fn test_ping_v4() {
        ping_loopback(Family::V4, "127.0.0.1");
    }

    #[test]
    fn test_ping_v6() {
        ping_loopback(Family::V6, "::1");
    }
}
