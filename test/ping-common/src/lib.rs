//! What test/ping and test/ping-xtce share: their command line,
//!
//! ```text
//! program [-c count] v4|v6 host
//! ```
//!
//! the ICMP or ICMPv6 socket they open and connect to the host, the run
//! of a compiled script with the socket as its I/O object, and the
//! helpers their tests use.

use libexpectb::cmd::Cmds;
use libexpectb::xtce::Xtce;
use libexpectb::{Expectb, RunOptions};
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;

/// The status ping(8) exits with when it can't ping at all
pub const TROUBLE: i32 = 2;

/// Which ICMP an echo is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Family {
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
    pub fn word(self) -> &'static str {
        match self {
            Family::V4 => "v4",
            Family::V6 => "v6",
        }
    }
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub struct Args {
    /// Which ICMP to ping with
    pub family: Family,
    /// The host, as it was named
    pub host: String,
    /// How many requests to send, or None to send them until stopped
    pub count: Option<u64>,
}

/// Parse the command line.
///
/// # Arguments
///
/// * `program` - The program's name, for the usage message
/// * `args`    - The arguments, without the program's name
///
/// # Returns
///
/// What they ask for.
///
/// # Errors
///
/// Returns a message saying what is wrong.
pub fn parse_args(program: &str, args: &[String]) -> Result<Args, String> {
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
        return Err(format!("usage: {} [-c count] v4|v6 host", program));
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
pub fn open_socket(family: Family, host: &str) -> Result<OwnedFd, String> {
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

/// Give expectb's examples directory, where the scripts and the XTCE are.
///
/// # Returns
///
/// The directory.
pub fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// Run a compiled script with a socket connected to the host as its I/O
/// object, as the end of a ping.
///
/// # Arguments
///
/// * `args`   - What the command line asks for
/// * `cmds`   - The compiled script
/// * `xtce`   - The XTCE to run it with, or None for none
/// * `script` - The script's name to put before a run's error, or None
///
/// # Returns
///
/// True if a reply came, as ping(8) succeeds.
///
/// # Errors
///
/// Returns a message if the socket can't be opened or the run fails.
pub fn run(
    args: &Args,
    cmds: Cmds,
    xtce: Option<Box<dyn Xtce>>,
    script: Option<&str>,
) -> Result<bool, String> {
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
    if let Some(xtce) = xtce {
        expectb.set_xtce(xtce);
    }
    let ending = expectb.execute().map_err(|e| match script {
        Some(name) => format!("{}: {}", name, e),
        None => e.to_string(),
    })?;
    Ok(ending.success())
}

/// Parse the command line, ping as it asks, and exit as ping(8) does:
/// 0 if a reply came, 1 if none did, and TROUBLE if it couldn't ping.
///
/// # Arguments
///
/// * `program` - The program's name, for messages
/// * `ping`    - What pings, as the command line asks
pub fn main(program: &str, ping: fn(&Args) -> Result<bool, String>) -> ! {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match parse_args(program, &args).and_then(|a| ping(&a)) {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            eprintln!("{}: {}", program, message);
            TROUBLE
        }
    };
    std::process::exit(status);
}

pub use libexpectb::test_util::TestDir;

/// Ping a loopback address twice, for a test, if this system lets an
/// unprivileged user open an ICMP socket and has the address.
///
/// # Arguments
///
/// * `family` - Which ICMP
/// * `host`   - The loopback address
/// * `ping`   - What pings, as a command line would ask
///
/// # Panics
///
/// Panics if the ping fails or no reply comes.
pub fn ping_loopback(
    family: Family,
    host: &str,
    ping: fn(&Args) -> Result<bool, String>,
) {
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

/// Make the tests test_ping_v4 and test_ping_v6, which ping 127.0.0.1 and
/// ::1 with a ping function, through [`ping_loopback`].
///
/// # Arguments
///
/// * `$ping` - What pings, a `fn(&Args) -> Result<bool, String>`
#[macro_export]
macro_rules! loopback_tests {
    ($ping:path) => {
        #[test]
        fn test_ping_v4() {
            $crate::ping_loopback($crate::Family::V4, "127.0.0.1", $ping);
        }

        #[test]
        fn test_ping_v6() {
            $crate::ping_loopback($crate::Family::V6, "::1", $ping);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Give owned copies of some arguments.
    ///
    /// # Arguments
    ///
    /// * `args` - The arguments
    ///
    /// # Returns
    ///
    /// The copies.
    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_args() {
        let parse = |args: &[&str]| parse_args("ping", &strings(args));
        assert_eq!(
            parse(&["-c", "3", "v4", "localhost"]),
            Ok(Args {
                family: Family::V4,
                host: "localhost".to_string(),
                count: Some(3),
            })
        );
        assert_eq!(parse(&["v6", "::1"]).map(|a| a.count), Ok(None));
        assert!(parse(&["v5", "h"]).is_err());
        assert_eq!(
            parse(&["v4"]),
            Err("usage: ping [-c count] v4|v6 host".to_string())
        );
        assert!(parse(&["-c", "0", "v4", "h"]).is_err());
    }
}
