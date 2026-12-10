# Design: XTCE containers whose size varies

Status: implemented, as expectb(1) describes, with the differences
under [How it was built](#how-it-was-built). The questions review
settled, each as recommended, are under
[Settled in review](#settled-in-review).

Today an XTCE container can be matched, as `${C}` in a pattern or as
`$p: C = expect`, only if its size is fixed: its pattern is the
container's bytes, with the bits the XTCE fixes matched exactly and the
others as any byte. Most real protocols have packets whose size varies:
a CCSDS space packet's length field gives the size of what follows, and
a field such as a note's length may give the size of another. These
can't be matched today; the error says which field makes the size vary.

This design lets them be matched on streams and on datagrams. `match`
over a value already read, which the [XTCE design](xtce.html) lists as not
yet built, was part of it, and is left for later: see
[Left for later](#left-for-later).

## Goals

1. **Match a container whose size varies,** on a stream and on a
   datagram, with `${C}` in a pattern, `$p: C = expect` and `try ${C}`,
   as a fixed-size one is matched now.
2. **Memory fixed before the run,** as [allocation.md](allocation.html)
   needs: the most a container can hold is known when the script is
   parsed, from the XTCE, or is given with `max`.
3. **The XTCE decides the size,** not the script: the script names the
   container, and the length field, or whatever field gives a size, is
   read as the XTCE says.
4. **A packet that matches but doesn't decode isn't the container,** in
   a `match` as in an assignment, so that a packet whose CRC is wrong
   never runs a `try`'s commands. This holds for fixed-size containers
   too, which today run the `try` and fail when a field is read.
5. **Simple things simple:** `try ^ ${C}` and `$p: C = expect` need
   nothing new written when `C`'s size varies.

## How a container's size is found

The script's `Xtce` gains one method, which libexpectb calls as bytes
arrive:

```rust
/// How much of a container some bytes are, as a packet's first bytes
/// arrive: it may need more, know its whole length, or not be one.
fn measure(&mut self, container: XtceId, bytes: &[u8]) -> Measure;

pub enum Measure {
    /// Too few bytes to tell: at least this many more are needed
    Need(usize),
    /// The packet is this many bytes long, all of them counted
    Length(usize),
    /// The bytes can't start this container
    Not,
}
```

Its default, for an `Xtce` with no containers that vary, gives the
fixed size, so existing implementations needn't change.
libexpectb's Codec implements it with a call tcs-dynxtce would add,
`Mission::measure(node, bytes)`: decode as far as the bytes go, and say
either how long the packet is, once the fields that give its size have
been read, or how many more bytes are needed to read them. It must
allocate nothing, as `unpack` doesn't. This is a request to tcs-xtce:
`unpack` today fails with `Truncated` on a short packet, which says a
packet is incomplete but not by how much.

## The pattern of a container whose size varies

A container's pattern becomes its fixed prefix followed by the rest,
measured:

- **The prefix** is the container's bytes up to the first whose
  position or presence depends on a value, with the bits the XTCE fixes
  matched exactly, as now. For a CCSDS packet, that is the primary
  header, with the APID its restriction criteria give.
- **The rest** isn't a pattern. When a thread of the matcher reaches
  the end of the prefix, the command asks `measure` for the packet's
  length, reading more as `Need` asks, then takes exactly that many
  bytes.
- **The matcher's program** ends the prefix with a new instruction,
  `Measure(horn)`, which records that the horn has matched its prefix,
  as `Match(horn)` records a whole match now. The program's size, and
  so the matcher's memory, is the prefix's, known when the script is
  parsed.

## Matching on a stream

1. **The prefix is matched as any pattern is,** searching unless
   `^` anchors it, and competing with the other `try`s by the rules
   `match` has now: among the horns that matched, the first written
   wins, at the earliest place.
2. **The winning horn's packet is then read whole,** without the
   matcher: `measure` is asked, more is read as it needs, and the
   packet's bytes, which may be fewer or more than are buffered, are
   taken.
3. **The packet is then checked,** with the `Xtce`'s `check`. If it
   decodes, the `try` runs, with its capture the whole packet, of the
   container's type. If it doesn't, the `try` doesn't run: see the
   first [question settled in review](#settled-in-review).
4. **A timeout or end of input while the packet is read** ends the
   command as it does now: `timeout` or `eof`, with what came.
5. **A length longer than the container can be,** or than `max`,
   is `overrun`, with what came, as for a pattern now.

## Matching on a datagram

A read of a datagram socket gives one datagram, so a packet is a whole
datagram, and needs no reading after its prefix:

- The prefix is matched against the datagram, then `measure` is asked
  of the datagram's bytes.
- A datagram whose measured length is its own is the container, if it
  decodes; one longer or shorter isn't, and is taken whole, so the
  next command reads the next datagram: see the fifth
  [question settled in review](#settled-in-review).

## Memory

- **The most a container can hold** comes from the XTCE, with
  tcsxtce-parse's `max_bytes(node)`, when the script is parsed. It sizes
  the capture and the room a packet is read into, as a pattern's
  longest match does now.
- **A container with no most,** such as one whose size field may be
  large with no bound the XTCE gives, has no room known before the run,
  and is refused under `--mem-alloc=parsing-only`, unless the command
  gives `max`: see the second [question settled in review](#settled-in-review).
- **Measuring allocates nothing,** in libexpectb and, as asked, in
  tcsxtce-parse.

## What changes

| Where | What |
|---|---|
| `libexpectb/src/xtce.rs` | `measure` and `Measure` on the `Xtce` trait, with a default for fixed sizes |
| `libexpectb/src/nfa.rs`, `matcher.rs` | the `Measure(horn)` instruction, and the matcher recording a horn whose prefix matched |
| `libexpectb/src/cmd.rs` | `Expect` and `Match` reading a measured packet after its prefix, checking it, and the `try` not running when it doesn't decode |
| `libexpectb/src/xtce/codec.rs` | `pattern()` giving a varying container's prefix, and `measure` with tcsxtce-parse |
| tcsxtce-parse | `Mission::measure(node, bytes)`, allocating nothing (a request) |
| `expectb-cmd/docs/expectb.1`, `docs/xtce.md` | containers that vary, the rule for a packet that doesn't decode |
| tests | a CCSDS-like packet with a length field back to back on a stream, split across reads, on datagrams, too long, cut short by a timeout, and with a wrong CRC in a `match` |

Table: What changes, and where

## How it was built

- **No `Measure` instruction.** A varying container's pattern is its
  prefix, and the horn ends there, as any pattern's does, at a
  `Match`. Once the command has decided, the winning horn's packet is
  read whole, outside the matcher, by `Expectb::take_measured()`, so
  the matcher and its memory are unchanged. The horns compete over
  their prefixes, by the rules a `match` has.
- **The prefix's fixed bits** are found as a fixed container's are, by
  packing it many times, with a field whose size varies given contents
  of every length from none to its longest, which is what the container
  holds beyond its other fields; the codec works out the field that
  gives the size, so a bit of it is fixed only if no packet can set it.
  The prefix's length comes from tcs-xtce's model, `static_end()` over
  the container's items.
- **`Xtce` gains `prefix()` and `measure()`,** each with a default for
  an XTCE that matches only containers of fixed size;
  libexpectb's Codec implements them with tcs-dynxtce's
  `Mission::measure`, tcs-xtce's PR #37.
- **The command's `max`** limits a packet as the container's most
  does: a packet longer than either is `overrun`.
- **The tests** match packets whose size varies back to back with one
  of fixed size on a stream, read whole and three bytes at a time, one
  the input ends inside, one longer than `max`, and, on datagrams, one
  that is exactly a packet, one with a byte more, and one cut short;
  and, in the expectb command, that reading them allocates nothing under
  `--mem-alloc=parsing-only`, and that they are matched over real
  sockets: from a device on a TCP connection writing three bytes at a
  time and closing inside a packet, and from one on a UDP socket
  answering a request with datagrams, among them one a byte too long and
  one cut short.

## Settled in review

Each was settled as recommended.

1. **A packet that matches a `try`'s container but doesn't decode,**
   such as one with a wrong CRC: the `try` doesn't run; the packet's
   bytes are taken, and `otherwise` runs with them, as `nomatch` is the
   value of an assignment now. Going on to try the other `try`s against
   the same bytes would let a packet be taken for a container it isn't,
   only because the right one failed its check.
2. **A container with no most size:** refused under
   `--mem-alloc=parsing-only`, saying to give `max`, as an unbounded
   pattern is now; with `max n`, a packet longer than `n` is `overrun`.
3. **`match` over a value** isn't needed now, and is left for later;
   see [Left for later](#left-for-later).
4. **A container whose first field varies,** so that its prefix is
   empty and would match anywhere: a syntax error, saying the container
   has no fixed bytes to find it by. Bytes already read can still be
   checked to be one, as `$p: C = $bytes;` checks them now.
5. **A datagram whose measured length differs from its own:** not the
   container, so `nomatch`, as a datagram is one packet. Taking the
   measured length and dropping or keeping the rest suits streams, not
   datagrams.

## Left for later

- **`match` over a value already read,** as `match $d { try ^ ${A} {
  ... } ... }`, choosing which container some bytes are without reading.
  It isn't needed now: an assignment, as `$p: C = $d;`, already checks
  bytes to be one container, and is `nomatch` if they aren't. When it
  is wanted, the same matcher would run over the value's bytes, with
  `$` their end, no `timeout` or `eof`, and a container measured
  against the bytes; the syntax would be `match <value> {`, with no
  options, rather than a keyword, as `match in $d {`, which reads less
  like Rust.
