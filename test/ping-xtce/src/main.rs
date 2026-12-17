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
//! its fields as `${/ICMP/SequenceNumber}` and the like, with an
//! [`Xtce`] this program makes with libexpectb's XtceDoc, which reads
//! the document with tcs-xtce's run-time codec.
//!
//! It opens an ICMP or ICMPv6 socket, on Linux an unprivileged "ping"
//! socket, connects it to the host, and runs pingv4.expectb or
//! pingv6.expectb with the socket as its I/O object. It pings until it is
//! stopped, or `-c` times. examples/ping's own scripts, which test/ping
//! runs, write the same messages with typed values instead.

use expectb_ping_common::{examples, run, Args, Family};
use libexpectb::expr::Num;
use libexpectb::functions::Functions;
use libexpectb::parse::{compile_with_xtce, CompileOptions};
use libexpectb::value::Value;
use libexpectb::xtce::{Codec, XtceDoc};

/// Count every allocation, so that the run is checked, as expectb's
/// default, --mem-alloc=parsing-only, checks it
#[global_allocator]
static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;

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
    let codec = XtceDoc::read("ping/icmp.xtce", &read("ping/icmp.xtce")?)
        .map_err(|e| e.message)?
        .codec();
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
    run(args, cmds, Some(Box::new(codec)), None)
}

/// Ping as the command line asks, and exit as ping(8) does.
fn main() {
    expectb_ping_common::main("ping-xtce", ping);
}

#[cfg(test)]
mod tests {
    use super::*;
    use expectb_ping_common::TestDir;
    use libexpectb::{Expectb, RunOptions};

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

    expectb_ping_common::loopback_tests!(ping);
}
