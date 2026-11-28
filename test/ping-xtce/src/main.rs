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
//! makes with tcs-xtce's run-time codec, tcs-xtce-dynamic.
//!
//! It opens an ICMP or ICMPv6 socket, on Linux an unprivileged "ping"
//! socket, connects it to the host, and runs pingv4.expectb or
//! pingv6.expectb with the socket as its I/O object. It pings until it is
//! stopped, or `-c` times. examples/ping's own scripts, which test/ping
//! runs, write the same messages with typed values instead.

use libexpectb::expr::{Num, NumKind, NumType, Order, Prim, Raw};
use libexpectb::functions::Functions;
use libexpectb::parse::{compile_with_xtce, CompileOptions};
use libexpectb::value::Value;
use libexpectb::xtce::{Xtce, XtceId, XtceType, XtceValue};
use libexpectb::{Expectb, RunOptions};
use std::cell::RefCell;
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use tcs_xtce::buffer::Buffer;
use tcs_xtce_dynamic::{
    Datum, Mission, NodeId, Scratch, SlotId, SpaceSystemId, Store,
};
use tcs_xtce_model::model::{self, Encoding};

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

/// A mission's XTCE, as tcs-xtce-dynamic reads it, with the current value
/// of each of its parameters: what a script's `${...}` names come from.
struct Codec {
    /// The mission
    mission: Mission,
    /// Each parameter's current value
    store: Store,
    /// Where unpacking puts the values it decodes, until they are
    /// committed to the store
    scratch: Scratch,
    /// The values of the latest container decoded to read a field of a
    /// script's value, kept apart from the current values
    decoded: Store,
    /// Where pack() packs a container
    out: Buffer,
    /// The parameters and containers looked up, by the handle given for
    /// each: the handle is the index
    handles: RefCell<Vec<Handle>>,
}

/// What a handle libexpectb holds stands for.
#[derive(Clone, Debug)]
enum Handle {
    /// A parameter's slot, and the type of its value
    Parameter(SlotId, XtceType),
    /// A container
    Container(NodeId),
    /// A SpaceSystem
    SpaceSystem(SpaceSystemId),
}

impl Codec {
    /// Read a mission's XTCE.
    ///
    /// # Arguments
    ///
    /// * `xtce` - The text of the document
    ///
    /// # Returns
    ///
    /// The codec, with no values yet.
    ///
    /// # Errors
    ///
    /// Returns a message if the document can't be read or resolved.
    fn new(xtce: &[u8]) -> Result<Codec, String> {
        let mission =
            Mission::read_from([xtce]).map_err(|e| format!("{:?}", e))?;
        let store = mission.store();
        let decoded = mission.store();
        let scratch = mission.scratch();
        Ok(Codec {
            mission,
            store,
            scratch,
            decoded,
            out: Buffer::with_capacity(0),
            handles: RefCell::new(Vec::new()),
        })
    }

    /// Give a handle for something looked up.
    ///
    /// # Arguments
    ///
    /// * `handle` - What it stands for
    ///
    /// # Returns
    ///
    /// The handle.
    fn handle(&self, handle: Handle) -> XtceId {
        let mut handles = self.handles.borrow_mut();
        handles.push(handle);
        XtceId(handles.len() - 1)
    }

    /// Give the slot and type a handle stands for.
    ///
    /// # Arguments
    ///
    /// * `id` - The handle
    ///
    /// # Returns
    ///
    /// The slot and type, or None if it isn't a parameter's.
    fn parameter_of(&self, id: XtceId) -> Option<(SlotId, XtceType)> {
        match self.handles.borrow().get(id.0)? {
            Handle::Parameter(slot, ty) => Some((*slot, *ty)),
            Handle::Container(_) | Handle::SpaceSystem(_) => None,
        }
    }

    /// Give the SpaceSystem a relative path is taken from.
    ///
    /// # Arguments
    ///
    /// * `base` - Its handle, or None for the top
    ///
    /// # Returns
    ///
    /// The SpaceSystem.
    ///
    /// # Errors
    ///
    /// Returns a message if the handle isn't a SpaceSystem's.
    fn base_of(&self, base: Option<XtceId>) -> Result<SpaceSystemId, String> {
        match base {
            None => Ok(self.mission.top()),
            Some(id) => match self.handles.borrow().get(id.0) {
                Some(Handle::SpaceSystem(space)) => Ok(*space),
                _ => Err("not a SpaceSystem".to_string()),
            },
        }
    }

    /// Give the container a handle stands for.
    ///
    /// # Arguments
    ///
    /// * `id` - The handle
    ///
    /// # Returns
    ///
    /// The container.
    ///
    /// # Errors
    ///
    /// Returns a message if it isn't a container's.
    fn container_of(&self, id: XtceId) -> Result<NodeId, String> {
        match self.handles.borrow().get(id.0) {
            Some(Handle::Container(node)) => Ok(*node),
            _ => Err("not a container".to_string()),
        }
    }

    /// Give a handle for a parameter's slot, with the type of its value as
    /// a script holds it.
    ///
    /// # Arguments
    ///
    /// * `slot` - The slot
    ///
    /// # Returns
    ///
    /// The handle and type.
    ///
    /// # Errors
    ///
    /// Returns a message for a type a script can't hold.
    fn slot_handle(&self, slot: SlotId) -> Result<(XtceId, XtceType), String> {
        let ty = script_type(self.mission.slot_type(slot).model())?;
        Ok((self.handle(Handle::Parameter(slot, ty)), ty))
    }
}

/// Give the type a script holds a value of an XTCE type as.
///
/// # Arguments
///
/// * `vt` - The XTCE type, as tcs-xtce's model gives it
///
/// # Returns
///
/// The type.
///
/// # Errors
///
/// Returns a message for a type a script can't hold: an enumeration, a
/// string, an aggregate, an array, or a calibrated value.
fn script_type(vt: &model::VType) -> Result<XtceType, String> {
    let order = |o: &model::Order, bits: i64| match (o, bits) {
        (_, 8) => Ok(None),
        (model::Order::Be, _) => Ok(Some(Order::Be)),
        (model::Order::Le, _) => Ok(Some(Order::Le)),
        _ => Err(format!("{}: its byte order has no expectb type", vt.key)),
    };
    let num = |prim, order| Ok(XtceType::Num(NumType { prim, order }));
    match (vt.kind.as_str(), &vt.enc) {
        ("int", Encoding::Int(e)) if vt.calibrator.is_none() => {
            let prim = match (e.bits, e.signed()) {
                (8, false) => Prim::U8,
                (16, false) => Prim::U16,
                (32, false) => Prim::U32,
                (64, false) => Prim::U64,
                (8, true) => Prim::I8,
                (16, true) => Prim::I16,
                (32, true) => Prim::I32,
                (64, true) => Prim::I64,
                (bits, _) => {
                    return Err(format!(
                        "{}: {} bits has no expectb type",
                        vt.key, bits
                    ))
                }
            };
            num(prim, order(&e.order, e.bits)?)
        }
        ("float", Encoding::Float(e)) if vt.calibrator.is_none() => {
            let prim = match e.bits {
                32 => Prim::F32,
                64 => Prim::F64,
                bits => {
                    return Err(format!(
                        "{}: a {}-bit float has no expectb type",
                        vt.key, bits
                    ))
                }
            };
            num(prim, order(&e.order, e.bits)?)
        }
        ("bool", Encoding::Int(e)) if e.bits == 8 => num(Prim::Bool, None),
        // An enumeration is its value, an integer of its encoding's size
        ("enum", Encoding::Int(e)) => {
            let prim = match (e.bits, e.signed()) {
                (8, false) => Prim::U8,
                (16, false) => Prim::U16,
                (32, false) => Prim::U32,
                (64, false) => Prim::U64,
                (8, true) => Prim::I8,
                (16, true) => Prim::I16,
                (32, true) => Prim::I32,
                (64, true) => Prim::I64,
                (bits, _) => {
                    return Err(format!(
                        "{}: {} bits has no expectb type",
                        vt.key, bits
                    ))
                }
            };
            num(prim, order(&e.order, e.bits)?)
        }
        // A string is its bytes, at most as many as it may hold
        ("string", Encoding::String(e)) => Ok(XtceType::Bytes(
            (e.fixed_bits.unwrap_or(e.max_bits).max(0) as usize).div_ceil(8),
        )),
        ("binary", Encoding::Binary(e)) => {
            Ok(XtceType::Bytes((e.bits as usize).div_ceil(8)))
        }
        (kind, _) => Err(format!(
            "{}: a {} parameter isn't supported yet",
            vt.key, kind
        )),
    }
}

/// Give a parameter's value in a store, as a script holds it.
///
/// # Arguments
///
/// * `store` - The store
/// * `slot`  - The parameter's slot
/// * `ty`    - The type a script holds it as
///
/// # Returns
///
/// The value, or None if it has none, or one of a kind a script can't
/// hold.
fn value_of(
    store: &Store,
    slot: SlotId,
    ty: XtceType,
) -> Option<XtceValue<'_>> {
    let num = |n: Num| match ty {
        XtceType::Num(t) => n.fit(t).ok().map(XtceValue::Num),
        XtceType::Bytes(_) => None,
    };
    match store.get(slot)? {
        Datum::Int(n) | Datum::Enum(n) => num(Num::int(n)),
        Datum::Float(x) => num(Num::float(x)),
        Datum::Bool(b) => Some(XtceValue::Num(Num::bool(b))),
        Datum::Binary(b) => Some(XtceValue::Bytes(b)),
        Datum::Str(s) => Some(XtceValue::Bytes(s.as_bytes())),
        _ => None,
    }
}

impl Xtce for Codec {
    fn space_system(
        &self,
        base: Option<XtceId>,
        path: &str,
    ) -> Result<XtceId, String> {
        let space = self
            .mission
            .space_system(self.base_of(base)?, path)
            .map_err(|e| format!("{:?}", e))?;
        Ok(self.handle(Handle::SpaceSystem(space)))
    }

    fn parameter(
        &self,
        base: Option<XtceId>,
        path: &str,
    ) -> Result<(XtceId, XtceType), String> {
        let slot = self
            .mission
            .parameter(self.base_of(base)?, path)
            .map_err(|e| format!("{:?}", e))?;
        self.slot_handle(slot)
    }

    fn container(
        &self,
        base: Option<XtceId>,
        path: &str,
    ) -> Result<(XtceId, Option<usize>), String> {
        let node = self
            .mission
            .container(self.base_of(base)?, path)
            .map_err(|e| format!("{:?}", e))?;
        let max = self.mission.max_bytes(node);
        Ok((self.handle(Handle::Container(node)), max))
    }

    fn entry(
        &self,
        container: XtceId,
        name: &str,
    ) -> Result<(XtceId, XtceType), String> {
        let node = self.container_of(container)?;
        let slot = self
            .mission
            .entry(node, name)
            .map_err(|e| format!("{:?}", e))?;
        self.slot_handle(slot)
    }

    fn get(&self, parameter: XtceId) -> Option<XtceValue<'_>> {
        let (slot, ty) = self.parameter_of(parameter)?;
        value_of(&self.store, slot, ty)
    }

    fn set(
        &mut self,
        parameter: XtceId,
        value: XtceValue<'_>,
    ) -> Result<(), String> {
        let (slot, _) = self
            .parameter_of(parameter)
            .ok_or("not a parameter".to_string())?;
        // An enumeration is set by its value, and a string from text
        let kind = self.mission.slot_type(slot).kind().to_string();
        let datum = match value {
            XtceValue::Num(n) => match (n.kind, n.raw) {
                (NumKind::Typed(t), Raw::Bool(b)) if t.prim == Prim::Bool => {
                    Datum::Bool(b)
                }
                (_, Raw::Int(i)) if kind == "enum" => Datum::Enum(i),
                (_, Raw::Int(i)) => Datum::Int(i),
                (_, Raw::Float(x)) => Datum::Float(x),
                (_, Raw::Bool(b)) => Datum::Bool(b),
            },
            XtceValue::Bytes(b) if kind == "string" => Datum::Str(
                std::str::from_utf8(b)
                    .map_err(|_| "a string is UTF-8 text".to_string())?,
            ),
            XtceValue::Bytes(b) => Datum::Binary(b),
        };
        self.store.set(slot, datum).map_err(|e| format!("{:?}", e))
    }

    fn pack(
        &mut self,
        container: XtceId,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let node = self.container_of(container)?;
        let packed = self
            .mission
            .pack(node, &self.store, &mut self.out)
            .map_err(|e| format!("{:?}", e))?;
        out.clear();
        out.extend_from_slice(packed);
        Ok(())
    }

    /// The bytes the XTCE fixes are found by packing the container more
    /// than once, with different values of every field it leaves free:
    /// integers and binary fields all zeros and then all ones, strings
    /// empty, then filled with two characters whose bits between them
    /// differ from 0 in every place, and enumerations each of their
    /// values. The bits that are the same in every packing are fixed.
    fn pattern(&self, container: XtceId) -> Result<Vec<(u8, u8)>, String> {
        let node = self.container_of(container)?;
        let key = self.mission.path_of_node(node);
        let model = self
            .mission
            .model()
            .nodes
            .iter()
            .find(|n| n.get().key == key)
            .ok_or_else(|| format!("{} isn't in the model", key))?;
        // Every scalar the container leaves free, with its type
        let mut slots = Vec::new();
        for (_, local) in &model.get().fields {
            let name = &local.get().name;
            let found = self
                .mission
                .entry_slots(node, name)
                .map_err(|e| format!("{:?}", e))?;
            slots.extend(found.iter());
        }
        let labels: Vec<Vec<i64>> = slots
            .iter()
            .map(|s| {
                let t = self.mission.slot_type(*s);
                t.labels().iter().map(|(_, v)| *v).collect()
            })
            .collect();
        let variants = labels.iter().map(Vec::len).max().unwrap_or(0).max(3);
        let mut packed: Vec<Vec<u8>> = Vec::new();
        for k in 0..variants {
            let mut store = self.mission.store();
            for (slot, labels) in slots.iter().zip(&labels) {
                let vt = self.mission.slot_type(*slot);
                let text;
                let bytes;
                let datum = match (vt.kind(), &vt.model().enc) {
                    ("enum", _) => {
                        Datum::Enum(labels[k % labels.len()] as i128)
                    }
                    ("bool", _) => Datum::Bool(k % 2 == 1),
                    ("int", Encoding::Int(e)) => {
                        Datum::Int(match (k % 2 == 1, e.signed()) {
                            (false, _) => 0,
                            (true, true) => -1,
                            (true, false) => (1i128 << e.bits) - 1,
                        })
                    }
                    ("binary", Encoding::Binary(e)) => {
                        let fill = if k % 2 == 1 { 0xff } else { 0 };
                        bytes = vec![fill; (e.bits as usize).div_ceil(8)];
                        Datum::Binary(&bytes)
                    }
                    ("string", Encoding::String(e)) => {
                        let n = (e.fixed_bits.unwrap_or(e.max_bits).max(0)
                            as usize)
                            / 8;
                        text = match k % 3 {
                            0 => String::new(),
                            1 => "\x7f".repeat(n),
                            _ => "\u{ff}".repeat(n / 2),
                        };
                        Datum::Str(&text)
                    }
                    (kind, _) => {
                        return Err(format!(
                            "a {} field isn't supported in a pattern",
                            kind
                        ))
                    }
                };
                store.set(*slot, datum).map_err(|e| format!("{:?}", e))?;
            }
            let mut out = Buffer::with_capacity(
                self.mission.max_bytes(node).unwrap_or(0),
            );
            let bytes = self
                .mission
                .pack(node, &store, &mut out)
                .map_err(|e| format!("{:?}", e))?;
            packed.push(bytes.to_vec());
        }
        let first = &packed[0];
        if packed.iter().any(|p| p.len() != first.len()) {
            return Err("its size isn't fixed".to_string());
        }
        Ok((0..first.len())
            .map(|i| {
                let differ =
                    packed.iter().fold(0u8, |d, p| d | (p[i] ^ first[i]));
                (first[i], !differ)
            })
            .collect())
    }

    fn check(&mut self, container: XtceId, bytes: &[u8]) -> Result<(), String> {
        let node = self.container_of(container)?;
        self.mission
            .unpack(node, bytes, &mut self.scratch)
            .map(|_| ())
            .map_err(|e| format!("{:?}", e))
    }

    fn field(
        &mut self,
        container: XtceId,
        bytes: &[u8],
        entry: XtceId,
    ) -> Result<XtceValue<'_>, String> {
        let node = self.container_of(container)?;
        let (slot, ty) =
            self.parameter_of(entry).ok_or("not a field".to_string())?;
        self.mission
            .unpack(node, bytes, &mut self.scratch)
            .map_err(|e| format!("{:?}", e))?;
        // Only this entry is read, so only it is cleared of the last
        // container's value
        self.decoded.clear(slot);
        self.decoded
            .commit(&self.scratch)
            .map_err(|e| format!("{:?}", e))?;
        value_of(&self.decoded, slot, ty).ok_or("it has no value".to_string())
    }

    fn unpack(
        &mut self,
        container: XtceId,
        bytes: &[u8],
    ) -> Result<(), String> {
        let node = self.container_of(container)?;
        self.mission
            .unpack(node, bytes, &mut self.scratch)
            .map_err(|e| format!("{:?}", e))?;
        self.store
            .commit(&self.scratch)
            .map_err(|e| format!("{:?}", e))
    }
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
    let codec = Codec::new(&read("ping/icmp.xtce")?)?;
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

    #[test]
    fn test_codec_types() {
        let xtce = std::fs::read(examples().join("ping/icmp.xtce")).unwrap();
        let codec = Codec::new(&xtce).unwrap();
        let word = |w| XtceType::Num(NumType::parse(w).unwrap());
        assert_eq!(codec.parameter(None, "/ICMP/Type").unwrap().1, word("u8"));
        assert_eq!(
            codec.parameter(None, "/ICMP/SequenceNumber").unwrap().1,
            word("u16be")
        );
        assert_eq!(
            codec.parameter(None, "/ICMP/Data").unwrap().1,
            XtceType::Bytes(16)
        );
        let (request, max) =
            codec.container(None, "/ICMP/V4/EchoRequest").unwrap();
        assert_eq!(max, Some(24));
        assert!(codec.entry(request, "Checksum").is_ok());
        assert!(codec.parameter(None, "/ICMP/Nothing").is_err());
        // Type and Code, the first two bytes, are what the criteria fix
        for (path, ty) in
            [("/ICMP/V4/EchoReply", 0), ("/ICMP/V6/EchoReply", 129)]
        {
            let (reply, _) = codec.container(None, path).unwrap();
            let bytes = codec.pattern(reply).unwrap();
            assert_eq!(bytes.len(), 24);
            assert_eq!(bytes[..2], [(ty, 0xff), (0, 0xff)]);
            assert!(
                bytes[2..].iter().all(|(_, mask)| *mask == 0),
                "{:?}",
                bytes
            );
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
        let dir = std::env::temp_dir()
            .join(format!("expectb-ping-xtce-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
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
        std::fs::remove_dir_all(&dir).unwrap();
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
        let dir = std::env::temp_dir().join(format!(
            "expectb-ping-xtce-{}-{}",
            name,
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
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
        std::fs::remove_dir_all(&dir).unwrap();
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

    #[test]
    fn test_other_kinds() {
        // Enumerations, strings, and the members and elements of
        // aggregates and arrays, set, packed, matched and read back
        let xtce = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("types.xtce"),
        )
        .unwrap();
        let codec = Codec::new(&xtce).unwrap();
        let script = "${/T/Mode} = 2; ${/T/Name} = \"abcd\"; \
            ${/T/Att.x} = 1; ${/T/Att.y} = 2; \
            ${/T/Arr[0]} = 3; ${/T/Arr[1]} = 4; ${/T/Arr[2]} = 5; \
            $r = pack ${/T/Rec}; send $r; \
            space_system ${/T} { \
                $v: Rec = expect; \
                send $v.Mode $v.Name $v.Att.y $v.Arr[2]; \
                if ${Mode} == 2 { send \"e\"; } \
            }";
        let compiled = compile_with_xtce(
            script,
            &CompileOptions::default(),
            &Functions::builtin(),
            &[],
            Some(&codec),
        )
        .unwrap_or_else(|e| panic!("{}", e));
        let dir = std::env::temp_dir()
            .join(format!("expectb-ping-xtce-kinds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (input, output) = (dir.join("in"), dir.join("out"));
        std::fs::write(
            &input,
            b"\x01wxyz\x00\x07\x00\x08\x00\x09\x00\x0a\x00\x0b",
        )
        .unwrap();
        let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
        let io = libexpectb::io::open("file", &[i, o]).unwrap();
        let mut expectb =
            Expectb::new(io, compiled.cmds, &RunOptions::default()).unwrap();
        expectb.set_xtce(Box::new(codec));
        let ending = expectb.execute();
        drop(expectb);
        let sent = std::fs::read(&output).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(ending.is_ok(), "{:?}", ending);
        assert_eq!(
            sent,
            b"\x02abcd\x00\x01\x00\x02\x00\x03\x00\x04\x00\x05\
              \x01wxyz\x00\x08\x00\x0be"
        );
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
