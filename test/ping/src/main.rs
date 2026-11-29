//! Ping a host with examples/ping's expectb scripts, as ping(8) does.
//!
//! ```text
//! ping [-c count] v4|v6 host
//! ```
//!
//! It reads examples/ping/icmp.xtce with tcs-xtce's callbacks, and gives
//! the script what the XTCE says of an echo message as variables: the
//! request's and the reply's Type, their Code, and a value of each other
//! field's type. It opens an ICMP or ICMPv6 socket, on Linux an
//! unprivileged "ping" socket, connects it to the host, and runs
//! pingv4.expectb or pingv6.expectb with the socket as its I/O object.
//! It pings until it is stopped, or `-c` times.
//!
//! The scripts write the fields with typed values until expectb reads
//! XTCE itself; then the scripts will name the containers, and this
//! program will only open the socket.

use libexpectb::expr::{Num, NumType, Order, Prim};
use libexpectb::parse::{compile_with_options, CompileOptions};
use libexpectb::value::Value;
use libexpectb::{Expectb, RunOptions};
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use tcs_xtce::handler::{parse, Observer, Observing};
use tcs_xtce::{
    BinaryParameterType, ComparisonType, EntryListChoice,
    IntegerParameterChoice, IntegerParameterType, IntegerValueChoice,
    ParameterType, ParameterTypeSetChoice, RestrictionCriteriaChoice,
    SequenceContainerType, SpaceSystemType,
};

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
        return Err("usage: ping [-c count] v4|v6 host".to_string());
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

/// A parameter type, as far as expectb needs it.
#[derive(Clone, Debug, PartialEq)]
enum FieldType {
    /// An integer, as the expectb type of its size, sign and byte order
    Int(NumType),
    /// Bytes, of this many
    Binary(usize),
}

/// What one SpaceSystem defines itself, with the SpaceSystems inside it.
#[derive(Debug, Default)]
struct System {
    /// Its name
    name: String,
    /// Its parameter types, by name
    types: Vec<(String, FieldType)>,
    /// Its parameters: each name and the reference to its type
    params: Vec<(String, String)>,
    /// Its containers
    containers: Vec<Container>,
    /// The SpaceSystems inside it
    children: Vec<System>,
}

/// A sequence container, as far as expectb needs it.
#[derive(Clone, Debug, Default)]
struct Container {
    /// Its name
    name: String,
    /// The parameters of its entry list, in order, as references
    entries: Vec<String>,
    /// The container it restricts, if any, as a reference
    base: Option<String>,
    /// Its restriction criteria: each parameter, as a reference, and the
    /// value it must have
    restrictions: Vec<(String, String)>,
}

/// Reads an XTCE document with tcs-xtce's callbacks, building a System
/// for each SpaceSystem as tcs-xtce finishes reading it. Each callback
/// gets an element once its children have been read, so a SpaceSystem's
/// own SpaceSystems are the last ones built before it.
#[derive(Debug, Default)]
struct Reader {
    /// The SpaceSystems built and not yet put in the one around them
    done: Vec<System>,
}

impl Observer for Reader {
    fn space_system_type(
        &mut self,
        v: &SpaceSystemType,
    ) -> tcs_xtce::Result<()> {
        let mut system = System {
            name: v.name.clone(),
            ..System::default()
        };
        let children = self.done.len() - v.space_system.len();
        system.children = self.done.split_off(children);
        let Some(tm) = &v.telemetry_meta_data else {
            self.done.push(system);
            return Ok(());
        };
        for item in tm.parameter_type_set.iter().flat_map(|s| &s.items) {
            match item {
                ParameterTypeSetChoice::IntegerParameterType(t) => {
                    system.types.push((t.name.clone(), integer_type(t)?))
                }
                ParameterTypeSetChoice::BinaryParameterType(t) => {
                    system.types.push((t.name.clone(), binary_type(t)?))
                }
                _ => {
                    return Err(tcs_xtce::Error::new(format!(
                        "{}: only integer and binary parameter types are \
                         supported",
                        v.name
                    )))
                }
            }
        }
        for item in tm.parameter_set.iter().flat_map(|s| &s.items) {
            if let tcs_xtce::ParameterSetChoice::Parameter(p) = item {
                system.params.push(parameter(p));
            }
        }
        for c in tm.container_set.iter().flat_map(|s| &s.sequence_container) {
            system.containers.push(container(c));
        }
        self.done.push(system);
        Ok(())
    }
}

/// Give the expectb type of an XTCE integer type.
///
/// # Arguments
///
/// * `t` - The integer type
///
/// # Returns
///
/// The type.
///
/// # Errors
///
/// Returns an error for a size expectb has no type for.
fn integer_type(t: &IntegerParameterType) -> tcs_xtce::Result<FieldType> {
    let encoding = match &t.choice {
        Some(IntegerParameterChoice::IntegerDataEncoding(e)) => e,
        _ => {
            return Err(tcs_xtce::Error::new(format!(
                "{}: an integer type needs an IntegerDataEncoding",
                t.name
            )))
        }
    };
    let signed = t.signed.unwrap_or(true);
    let prim = match (encoding.size_in_bits.unwrap_or(32), signed) {
        (8, false) => Prim::U8,
        (16, false) => Prim::U16,
        (32, false) => Prim::U32,
        (64, false) => Prim::U64,
        (8, true) => Prim::I8,
        (16, true) => Prim::I16,
        (32, true) => Prim::I32,
        (64, true) => Prim::I64,
        (bits, _) => {
            return Err(tcs_xtce::Error::new(format!(
                "{}: {} bits isn't a size expectb has a type for",
                t.name, bits
            )))
        }
    };
    // XTCE's byte order is most significant byte first unless it says
    let order = match (prim, encoding.byte_order.as_deref()) {
        (Prim::U8 | Prim::I8, _) => None,
        (_, Some("leastSignificantByteFirst")) => Some(Order::Le),
        _ => Some(Order::Be),
    };
    Ok(FieldType::Int(NumType { prim, order }))
}

/// Give the size of an XTCE binary type.
///
/// # Arguments
///
/// * `t` - The binary type
///
/// # Returns
///
/// Its size.
///
/// # Errors
///
/// Returns an error for a size that isn't fixed, or isn't whole bytes.
fn binary_type(t: &BinaryParameterType) -> tcs_xtce::Result<FieldType> {
    let bits = match &t.choice {
        Some(tcs_xtce::BinaryParameterChoice::BinaryDataEncoding(e)) => {
            match &e.size_in_bits.choice {
                IntegerValueChoice::FixedValue(bits) => Some(*bits),
                _ => None,
            }
        }
        _ => None,
    };
    match bits {
        Some(bits) if bits > 0 && bits % 8 == 0 => {
            Ok(FieldType::Binary(bits as usize / 8))
        }
        _ => Err(tcs_xtce::Error::new(format!(
            "{}: a binary type needs a fixed size in whole bytes",
            t.name
        ))),
    }
}

/// Give a parameter's name and type reference.
///
/// # Arguments
///
/// * `p` - The parameter
///
/// # Returns
///
/// Its name and type reference.
fn parameter(p: &ParameterType) -> (String, String) {
    (p.name.clone(), p.parameter_type_ref.clone())
}

/// Give what expectb needs of a sequence container.
///
/// # Arguments
///
/// * `c` - The container
///
/// # Returns
///
/// Its name, entries, base and restrictions.
fn container(c: &SequenceContainerType) -> Container {
    let entries = c
        .entry_list
        .items
        .iter()
        .filter_map(|e| match e {
            EntryListChoice::ParameterRefEntry(p) => {
                Some(p.parameter_ref.clone())
            }
            _ => None,
        })
        .collect();
    let comparison =
        |c: &ComparisonType| (c.parameter_ref.clone(), c.value.clone());
    let (base, restrictions) = match &c.base_container {
        None => (None, Vec::new()),
        Some(b) => (
            Some(b.container_ref.clone()),
            match b.restriction_criteria.as_ref().map(|r| &r.choice) {
                Some(RestrictionCriteriaChoice::Comparison(c)) => {
                    vec![comparison(c)]
                }
                Some(RestrictionCriteriaChoice::ComparisonList(l)) => {
                    l.comparison.iter().map(comparison).collect()
                }
                _ => Vec::new(),
            },
        ),
    };
    Container {
        name: c.name.clone(),
        entries,
        base,
        restrictions,
    }
}

impl System {
    /// Find the SpaceSystem an absolute path leads to, and the name the
    /// path ends with.
    ///
    /// # Arguments
    ///
    /// * `path` - The path, such as `/ICMP/V4/EchoRequest`
    ///
    /// # Returns
    ///
    /// The SpaceSystem and the last name.
    ///
    /// # Errors
    ///
    /// Returns a message if the path isn't absolute, or names a
    /// SpaceSystem there isn't.
    fn locate<'a, 'p>(
        &'a self,
        path: &'p str,
    ) -> Result<(&'a System, &'p str), String> {
        let mut parts = path
            .strip_prefix('/')
            .ok_or_else(|| format!("{} isn't an absolute path", path))?
            .split('/')
            .collect::<Vec<_>>();
        let last = parts.pop().unwrap_or("");
        if parts.first() != Some(&self.name.as_str()) {
            return Err(format!("{} isn't in {}", path, self.name));
        }
        let mut system = self;
        for name in &parts[1..] {
            system = system
                .children
                .iter()
                .find(|c| c.name == *name)
                .ok_or_else(|| {
                    format!("no SpaceSystem {} in {}", name, path)
                })?;
        }
        Ok((system, last))
    }

    /// Find a container by its absolute path.
    ///
    /// # Arguments
    ///
    /// * `path` - The path
    ///
    /// # Returns
    ///
    /// The container.
    ///
    /// # Errors
    ///
    /// Returns a message if there is none.
    fn container(&self, path: &str) -> Result<&Container, String> {
        let (system, name) = self.locate(path)?;
        system
            .containers
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("no container {}", path))
    }

    /// Find a parameter's type by the parameter's absolute path. Its type
    /// reference is taken from the parameter's SpaceSystem.
    ///
    /// # Arguments
    ///
    /// * `path` - The parameter's path
    ///
    /// # Returns
    ///
    /// The parameter's type.
    ///
    /// # Errors
    ///
    /// Returns a message if there is no such parameter or type.
    fn param_type(&self, path: &str) -> Result<&FieldType, String> {
        let (system, name) = self.locate(path)?;
        let (_, type_ref) = system
            .params
            .iter()
            .find(|(p, _)| p == name)
            .ok_or_else(|| format!("no parameter {}", path))?;
        system
            .types
            .iter()
            .find(|(t, _)| t == type_ref)
            .map(|(_, t)| t)
            .ok_or_else(|| format!("no type {} for {}", type_ref, path))
    }
}

/// Make the absolute path of a reference made in a SpaceSystem: one that
/// is already absolute is kept, and a bare name is taken as being in the
/// SpaceSystem. Other relative paths aren't used by icmp.xtce.
///
/// # Arguments
///
/// * `system` - The SpaceSystem's path
/// * `name`   - The reference
///
/// # Returns
///
/// The absolute path.
fn absolute(system: &str, name: &str) -> String {
    match name.starts_with('/') {
        true => name.to_string(),
        false => format!("{}/{}", system, name),
    }
}

/// Read icmp.xtce and give the variables an echo script is started with:
/// the request's and the reply's Type and their Code, as the restriction
/// criteria of the family's EchoRequest and EchoReply give them; and for
/// each other field of an Echo, a value of its type: Checksum and
/// Identifier 0, for the kernel to fill in, SequenceNumber 1, and Data
/// as many bytes as it has, counting up, as ping(8)'s do.
///
/// # Arguments
///
/// * `xtce`   - The text of the XTCE document
/// * `family` - Which ICMP
///
/// # Returns
///
/// Each variable's name, without its `$`, and its value.
///
/// # Errors
///
/// Returns a message if the document can't be read, or doesn't define
/// what an echo script needs.
fn echo_variables(
    xtce: &[u8],
    family: Family,
) -> Result<Vec<(String, Value)>, String> {
    let mut reader = Observing(Reader::default());
    parse(xtce, &mut reader).map_err(|e| format!("icmp.xtce: {}", e))?;
    let root = reader.0.done.pop().ok_or("icmp.xtce has no SpaceSystem")?;
    let space = format!("/{}/{}", root.name, family.word().to_uppercase());
    let request = root.container(&format!("{}/EchoRequest", space))?;
    let reply = root.container(&format!("{}/EchoReply", space))?;
    let base = request
        .base
        .clone()
        .ok_or("EchoRequest has no base container")?;
    let echo_space = base.rsplit_once('/').map_or("", |(s, _)| s);
    let echo = root.container(&base)?;

    let mut vars = Vec::new();
    // A field's value, of its type
    let typed = |path: &str, value: i128| -> Result<Value, String> {
        match root.param_type(path)? {
            FieldType::Int(t) => Num::int(value)
                .fit(*t)
                .map(Value::Num)
                .map_err(|m| format!("{}: {}", path, m)),
            FieldType::Binary(_) => Err(format!("{} isn't an integer", path)),
        }
    };
    // The value a container's restrictions give a parameter
    let restricted = |c: &Container, field: &str| -> Result<Value, String> {
        let (path, value) = c
            .restrictions
            .iter()
            .find(|(p, _)| p.rsplit('/').next() == Some(field))
            .ok_or_else(|| format!("{} doesn't restrict {}", c.name, field))?;
        let value = value
            .parse::<i128>()
            .map_err(|_| format!("{}'s {} isn't an integer", c.name, field))?;
        typed(&absolute(&space, path), value)
    };
    vars.push(("request_type".to_string(), restricted(request, "Type")?));
    vars.push(("reply_type".to_string(), restricted(reply, "Type")?));
    vars.push(("code".to_string(), restricted(request, "Code")?));
    for entry in &echo.entries {
        let path = absolute(echo_space, entry);
        let field = entry.rsplit('/').next().unwrap_or(entry);
        let value = match (field, root.param_type(&path)?) {
            ("Type" | "Code", _) => continue,
            ("Checksum" | "Identifier", _) => typed(&path, 0)?,
            ("SequenceNumber", _) => typed(&path, 1)?,
            ("Data", FieldType::Binary(n)) => {
                Value::Bytes((0..*n).map(|i| (0x10 + i) as u8).collect())
            }
            (other, _) => return Err(format!("Echo has a field {}", other)),
        };
        vars.push((snake(field), value));
    }
    Ok(vars)
}

/// Write a field's name as an expectb name is written, as SequenceNumber
/// becomes sequence_number.
///
/// # Arguments
///
/// * `name` - The field's name
///
/// # Returns
///
/// The name.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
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

/// Give the directory examples/ping is in.
///
/// # Returns
///
/// The directory.
fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/ping")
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
    let dir = examples();
    let read = |name: &str| {
        std::fs::read(dir.join(name))
            .map_err(|e| format!("{}: {}", dir.join(name).display(), e))
    };
    let xtce = read("icmp.xtce")?;
    let name = format!("ping{}.expectb", args.family.word());
    let script = String::from_utf8(read(&name)?)
        .map_err(|_| format!("{} isn't UTF-8", name))?;

    let mut vars = echo_variables(&xtce, args.family)?;
    vars.push((
        "host".to_string(),
        Value::Bytes(args.host.as_bytes().to_vec()),
    ));
    let count = match args.count {
        Some(n) => Value::Num(
            Num::int(n as i128)
                .settle()
                .map_err(|m| format!("-c: {}", m))?,
        ),
        None => Value::NoneValue,
    };
    vars.push(("count".to_string(), count));
    let vars: Vec<(&str, Value)> =
        vars.iter().map(|(n, v)| (n.as_str(), v.clone())).collect();
    let compiled =
        compile_with_options(&script, &CompileOptions::default(), &vars)
            .map_err(|e| format!("{}: {}", name, e))?;

    let socket = open_socket(args.family, &args.host)?;
    let fd = socket.as_raw_fd().to_string();
    let io = libexpectb::io::open("fd", &[&fd]).map_err(|e| e.to_string())?;
    drop(socket);
    let options = RunOptions {
        log_user: false,
        ..RunOptions::default()
    };
    let mut expectb =
        Expectb::new(io, compiled.cmds, &options).map_err(|e| e.to_string())?;
    let ending = expectb.execute().map_err(|e| format!("{}: {}", name, e))?;
    Ok(ending.success())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match parse_args(&args).and_then(|a| ping(&a)) {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            eprintln!("ping: {}", message);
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

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_args() {
        assert_eq!(
            parse_args(&strings(&["-c", "3", "v4", "localhost"])),
            Ok(Args {
                family: Family::V4,
                host: "localhost".to_string(),
                count: Some(3),
            })
        );
        assert_eq!(
            parse_args(&strings(&["v6", "::1"])).map(|a| a.count),
            Ok(None)
        );
        assert!(parse_args(&strings(&["v5", "h"])).is_err());
        assert!(parse_args(&strings(&["v4"])).is_err());
        assert!(parse_args(&strings(&["-c", "0", "v4", "h"])).is_err());
    }

    /// Give a variable's value.
    fn var<'a>(vars: &'a [(String, Value)], name: &str) -> &'a Value {
        &vars.iter().find(|(n, _)| n == name).unwrap().1
    }

    /// Give a typed number, as the variables hold them.
    fn num(word: &str, n: i128) -> Value {
        Value::Num(Num::int(n).fit(NumType::parse(word).unwrap()).unwrap())
    }

    #[test]
    fn test_echo_variables() {
        let xtce = std::fs::read(examples().join("icmp.xtce")).unwrap();
        let v4 = echo_variables(&xtce, Family::V4).unwrap();
        assert_eq!(var(&v4, "request_type"), &num("u8", 8));
        assert_eq!(var(&v4, "reply_type"), &num("u8", 0));
        assert_eq!(var(&v4, "code"), &num("u8", 0));
        assert_eq!(var(&v4, "checksum"), &num("u16be", 0));
        assert_eq!(var(&v4, "identifier"), &num("u16be", 0));
        assert_eq!(var(&v4, "sequence_number"), &num("u16be", 1));
        match var(&v4, "data") {
            Value::Bytes(b) => assert_eq!(b.len(), 16),
            other => panic!("{:?}", other),
        }
        let v6 = echo_variables(&xtce, Family::V6).unwrap();
        assert_eq!(var(&v6, "request_type"), &num("u8", 128));
        assert_eq!(var(&v6, "reply_type"), &num("u8", 129));
    }

    #[test]
    fn test_scripts_compile() {
        let xtce = std::fs::read(examples().join("icmp.xtce")).unwrap();
        for family in [Family::V4, Family::V6] {
            let mut vars = echo_variables(&xtce, family).unwrap();
            vars.push(("host".to_string(), Value::Bytes(b"h".to_vec())));
            vars.push(("count".to_string(), Value::NoneValue));
            let vars: Vec<(&str, Value)> =
                vars.iter().map(|(n, v)| (n.as_str(), v.clone())).collect();
            let name = format!("ping{}.expectb", family.word());
            let script =
                std::fs::read_to_string(examples().join(&name)).unwrap();
            if let Err(e) =
                compile_with_options(&script, &CompileOptions::default(), &vars)
            {
                panic!("{}: {}", name, e);
            }
        }
    }

    #[test]
    fn test_scripts_match_replies() {
        // Each script, run on two replies read from a file, sends the
        // requests the XTCE describes and takes the replies, which are
        // matched whatever their Checksum and Identifier, as the kernel
        // fills those in; this checks ICMPv6 too where there is no IPv6
        let xtce = std::fs::read(examples().join("icmp.xtce")).unwrap();
        let dir = TestDir::new(format!("expectb-ping-{}", std::process::id()));
        for family in [Family::V4, Family::V6] {
            let mut vars = echo_variables(&xtce, family).unwrap();
            let byte = |name: &str| match var(&vars, name) {
                Value::Num(n) => n.to_string().parse::<u8>().unwrap(),
                other => panic!("{:?}", other),
            };
            let (request, reply) = (byte("request_type"), byte("reply_type"));
            let data = match var(&vars, "data") {
                Value::Bytes(b) => b.clone(),
                other => panic!("{:?}", other),
            };
            let (mut replies, mut requests) = (Vec::new(), Vec::new());
            for seq in [1u8, 2] {
                replies.extend([reply, 0, 0xab, 0xcd, 0x12, 0x34, 0, seq]);
                replies.extend(&data);
                requests.extend([request, 0, 0, 0, 0, 0, 0, seq]);
                requests.extend(&data);
            }
            let (input, output) = (dir.join("in"), dir.join("out"));
            std::fs::write(&input, &replies).unwrap();
            vars.push(("host".to_string(), Value::Bytes(b"h".to_vec())));
            vars.push(("count".to_string(), num("i64", 2)));
            let vars: Vec<(&str, Value)> =
                vars.iter().map(|(n, v)| (n.as_str(), v.clone())).collect();
            let name = format!("ping{}.expectb", family.word());
            let script =
                std::fs::read_to_string(examples().join(&name)).unwrap();
            let compiled = compile_with_options(
                &script,
                &CompileOptions::default(),
                &vars,
            )
            .unwrap();
            let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
            let io = libexpectb::io::open("file", &[i, o]).unwrap();
            let mut expectb =
                Expectb::new(io, compiled.cmds, &RunOptions::default())
                    .unwrap();
            let ending = expectb.execute().unwrap();
            assert!(ending.success(), "{}: {:?}", name, ending);
            drop(expectb);
            assert_eq!(std::fs::read(&output).unwrap(), requests, "{}", name);
        }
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
