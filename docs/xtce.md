# Design: XTCE types

Status: proposed, for review. Nothing here is implemented yet.

This builds on the XTCE notes of the [matching design](matching.md#looking-ahead-xtce-and-captures),
on [captures and names](captures.md), on [conditions and functions](conditions.md)
and on [no allocation while running](allocation.md). Everything expectb
knows about XTCE comes from [tcs-xtce](https://github.com/vomlehn/tcs-xtce):
the run-time codec this design needs is proposed in tcs-xtce's
`docs/runtime-codec-design.rst`, and the names this document uses from
it, such as `Mission`, are the ones proposed there.

## Goals

1. Let a script send and check packets that an XTCE document describes,
   naming containers, commands and parameters by their XTCE paths
   instead of writing their bytes out by hand.
2. Keep simple things simple. XTCE is optional: a script that uses none
   looks and runs exactly as it does now, and needs no XTCE document.
3. Keep the two levels apart, as the matching design proposes: `send`
   and `expect` deal in bytes, and `pack`, `unpack` and `match` over a
   value deal in structure.
4. Check everything that can be checked when the script is parsed:
   every path, every type and every literal. The XTCE document is read
   before the script is parsed, so the parser can look everything up.
5. Keep the memory a script needs known before it runs. Every value's
   storage comes from its type's encoding, which XTCE bounds.
6. Put none of XTCE's rules in expectb. Resolving names, inheritance,
   encodings, calibrations, CRCs and length fields are all tcs-xtce's.

## Reading the XTCE

The XTCE is read before the script is parsed:

1. Read the XTCE document, or the several documents a mission is split
   across, into a tcs-xtce `Mission`, which resolves them.
2. Parse the script, looking names up in the `Mission`. A path that
   isn't there, or a value of the wrong type, is a parse error.
3. Make the `Expectb`, which takes the `Mission` and keeps it while the
   script runs.

### The command line

```
expectb -x mission.xml script.expectb socket:inet,dgram,udp host:port
expectb -x core.xml -x payload.xml script.expectb ...
```

- `-x file`, or `--xtce=file`, reads an XTCE document. It may be given
  more than once, for a mission split across documents, which are
  resolved together, as Yamcs loads them.
- Without `-x`, there is no `Mission`, and a script that uses an XTCE
  path gets a parse error saying that no XTCE document was given.
- `-x -` reads the document from standard input. The script and the
  XTCE can't both come from standard input.

### The library

The XTCE reaches libexpectb as an `Option`, so a program that has no
XTCE passes `None`:

```rust
let mission = match xtce_file {
    Some(path) => Some(Mission::read_from([File::open(path)?])?),
    None => None,
};
let functions = Functions::builtin();
let cmds = compile(&script, mission.as_ref(), &functions)?;
let mut eb = Expectb::new(read_size, max_retries, timeout, verbose, io,
                          cmds, mission, functions);
```

- `Mission::read_from` takes anything that implements `std::io::Read`,
  so the XTCE can be a file, a string (`text.as_bytes()`) or a buffer
  in memory. It takes several readers for a mission split across
  documents.
- `compile` borrows the `Mission` to look names up and to work out
  sizes. `Expectb::new` then owns it.
- The table of functions is given the same way: see
  [conditions.md](conditions.md#where-functions-come-from).
- `Expectb::new` checks that its `Mission` is the one the script was
  compiled with, by comparing their digests, so commands can't run
  against a different document from the one they were checked against.

## Names

XTCE names are paths in `${...}`, which
[captures.md](captures.md#names) gives to XTCE: every `${...}` is an
XTCE name, and a script's own names are bare, such as `$reply`.

| Example | Names |
|---|---|
| `${/SC/Tlm/HK}` | a container |
| `${/SC/Cmd/SetMode}` | a meta-command |
| `${/SC/Tlm/Temp}` | a parameter |
| `${/SC/Tlm/Attitude.q[2]}` | a member of an aggregate, an element of an array |
| `${Temp}`, `${Tlm/Temp}`, `${../Cmd/SetMode}` | relative paths: see below |

- **Paths are XTCE's own,** with `/` between SpaceSystems, and are
  resolved by tcs-xtce, with the rules XTCE documents use for their own
  references.
- **A script name can't be mistaken for an XTCE name,** since one is
  bare and the other is in `${...}`, so a script name can never hide a
  parameter.
- **With no XTCE,** any `${...}` is a parse error, saying that no XTCE
  document was given.

### Relative paths

A path that doesn't start with `/` is relative to the *current
SpaceSystem*, which `space_system` sets for a block:

```
space_system ${/SC/Tlm} {
    unpack ${HK} $raw;                    # /SC/Tlm/HK
    println "temperature " ${Temp};       # /SC/Tlm/Temp
    $frame = pack ${../Cmd/SetMode} {     # /SC/Cmd/SetMode
        mode = "SAFE";
    };
}
```

- **The rules are the ones XTCE documents use for their own
  references,** as tcs-xtce resolves them, so a path means in a script
  what it would mean written in the document at that SpaceSystem:
  - an unqualified name, `${Temp}`, is looked for in the current
    SpaceSystem, then in each one that encloses it;
  - a path starting with `.` or `..`, `${../Cmd/SetMode}`, is taken from
    the current SpaceSystem only;
  - any other relative path, `${Tlm/Temp}`, is looked for from the
    current SpaceSystem, then from each one that encloses it.
- **Outside any `space_system` block,** the current SpaceSystem is the
  top, above every document's root, so `${SC/Tlm/Temp}` names the same
  thing as `${/SC/Tlm/Temp}`.
- **Blocks nest,** and a relative path in `space_system` is taken from
  the enclosing one: `space_system ${Tlm} { ... }` inside
  `space_system ${/SC} { ... }` is `/SC/Tlm`.
- **Resolved when the script is parsed.** Every relative path is turned
  into an absolute one when the script is parsed, and an error message
  or a `-v` trace shows the absolute path, so it is always clear which
  parameter a name found. A relative path that finds nothing is a parse
  error, naming the SpaceSystems it was looked for in.
- **Inside a `pack` block,** the names on the left are relative to the
  container or meta-command being packed, as the CRC declaration's
  names are to the declaration.

- **Parameters aren't block-scoped.** An XTCE parameter holds its
  current value for the whole run, the way a ground system's table of
  current values does. `unpack` sets it, assignment sets it, and it
  keeps its value until one of them sets it again.

## Typed values

A value so far is bytes, or `nomatch`, `timeout` or `eof`
([captures.md](captures.md#the-value-of-an-expect-or-a-match)). A
parameter's value has its XTCE type instead: an integer, a float, an
enumeration, a boolean, a string, binary, a time, an aggregate or an
array.

- **Types are known when the script is parsed.** Every parameter's type
  is in the XTCE, so the parser knows the type of every value, and
  type mistakes are parse errors, not run-time errors.
- **Script names can hold typed values.** `$t = ${/SC/Tlm/Temp};` copies
  the value, and `$t` then has `Temp`'s type until it is bound again.
- **Typed values aren't bytes.** `send ${/SC/Tlm/Temp};` is a parse
  error: the bytes of a parameter depend on its container, so they come
  from `pack`. A parameter of a binary type is the exception, and can
  be used as bytes.
- **Engineering and raw values.** A parameter has a *raw* value, what is
  in the packet, such as a 12-bit sensor reading of 0 to 4095, and an
  *engineering* value, the raw value after the parameter's calibrator,
  such as 21.5 degrees C. A parameter's value is its engineering value.
  `raw ${/SC/Tlm/Temp}` is its raw value, as in `$r = raw ${Temp};`.
  Writing a raw value is described under
  [Packing](#packing-structure-to-bytes). Calibrators, and so `raw`,
  are deferred to phase 3: until then, a mission whose parameter has a
  calibrator is refused when it is read, as an unsupported construct
  is, and a parameter's value is its uncalibrated value.
- **A parameter with no value.** Reading a parameter that nothing has
  set, and that has no initial value in the XTCE, is an error when it
  happens, giving the line and the path.

### Literals

A literal written where a typed value is wanted is read as that type:

| Type | Literals |
|---|---|
| integer | `42`, `-7`, `0x2a` |
| float | `21.5`, `-1e-3`, or an integer |
| enumeration | its label, as a text string: `"SCIENCE"` |
| boolean | `true`, `false` |
| string | a text string: `"hello"` |
| binary | a hex string: `hex [de ad be ef]` |
| time | a text string in XTCE's form: `"2026-11-26T12:00:00Z"` |

A literal that isn't a value of its type is a parse error: an
enumeration label that isn't one of its labels, an integer outside its
valid range, or a string longer than its encoding allows. Reading an
enumeration's label from a text string means a label can be anything
XTCE allows, even a word that is a keyword in expectb, such as `"send"`.

Numbers and the `-` sign before them become values here. Until now,
numbers appeared only in `sleep` and in CRC declarations.

### Comparing

`==` and `!=` compare typed values by their type, and `<`, `<=`, `>`
and `>=` now compare the types that have an order: integers, floats
and times. The ordering
[conditions.md](conditions.md#conditions) kept back was waiting for
exactly these types.

```
unpack ${/SC/Tlm/HK} $raw;
if ${/SC/Tlm/Mode} != "SAFE" {
    eprintln "mode is " ${/SC/Tlm/Mode};
    exit failure;
}
if ${/SC/Tlm/Temp} > 40.0 {
    eprintln "too hot: " ${/SC/Tlm/Temp};
}
```

- Comparing values of two different types, or ordering an enumeration,
  is a parse error.
- Floats compare as IEEE 754 does, so a NaN is not equal to itself.
  XTCE comparisons with a tolerance are left for later.

### Printing

`print` and the others print a typed value in XTCE's XML form, the one
tcs-xtce writes in every language: an integer in decimal, a float in
its shortest form that reads back the same, an enumeration as its
label, a boolean as `true` or `false`, a time in ISO 8601, a string as
`text()` prints it, and binary as hex bytes, as bytes print now.

## Packing: structure to bytes

`pack` encodes a container or a meta-command into bytes, with no I/O:

```
$frame = pack ${/SC/Cmd/SetMode} {
    mode = "SCIENCE";
    duration = 30;
};
send hex [7e] $frame hex [7e];
```

- **Its value is bytes,** the packed container, so it can be sent,
  matched or kept like any other.
- **The block gives values.** Each entry is a name, `=`, and a value:
  for a meta-command, the name of one of its arguments; for a
  container, the name of one of its parameters as its entry list gives
  it. Names are written as they are in the XTCE, without `$`, as the
  parameters of a CRC declaration are. They are checked when the script
  is parsed.
- **Values not given in the block** come from the parameter's current
  value, then from its initial value in the XTCE. For a meta-command,
  an argument with neither is a parse error. For a container, a
  parameter with neither is an error when the `pack` runs.
- **The block is optional.** `pack ${/SC/Tlm/HK};` packs from current
  values alone, as a simulator sending telemetry would.
- **What XTCE fixes, tcs-xtce writes.** Restriction criteria, argument
  assignments, fixed values, length fields and CRCs are filled in by
  the codec, not by the script.
- **A container that can't be packed,** such as an abstract one, is a
  parse error.

Parameters can also be set outside a `pack`, with the same assignment
as a name: `${/SC/Tlm/Temp} = 21.5;`.

### Raw values

Deferred, with calibrators, to phase 3; this is the design for then.

Values given in a block or by assignment are engineering values, and
the codec runs the calibrator backwards to get the raw value it packs.
A test sometimes needs a raw value that no engineering value gives: one
outside the valid range, to see that the other end rejects it, or one
where the calibrator can't be run backwards, such as a spline that
isn't monotonic. `raw` before the name gives the raw value instead:

```
$frame = pack ${HK} {
    temp = 21.5;           # engineering: packs the raw value for 21.5
    raw pressure = 4095;   # raw: packs 4095 as it is
};
raw ${Temp} = 0;
```

- **A raw value is checked against its encoding only:** it must fit the
  encoding's bits, so `4095` fits 12 bits and `4096` doesn't, but it
  needn't be in the parameter's valid range. That is the point of it.
- **Its literal is the raw type's,** usually an integer, whatever the
  engineering type is.
- **`raw` reads the same way:** `raw ${Temp}`, written where a value
  goes, is the raw value, after a `raw ${Temp} = ...` or an `unpack`.
  `raw` is a keyword that goes before an XTCE name, on either side of
  `=`, not a function.

The block isn't a function call, so the rule in conditions.md that
calls never take named arguments still holds: names in a block, as in
a CRC declaration, and positions in a call.

## Unpacking: bytes to structure

`unpack` decodes bytes as a container and sets its parameters, with no
I/O:

```
$raw = expect hex [7e] .{0,512}? hex [7e];
unpack ${/SC/Tlm/HK} $raw;
println "temperature " ${/SC/Tlm/Temp};

$r = unpack ${/SC/Tlm/HK} $raw;      # assigned: carries on if it fails
if $r == nomatch {
    eprintln "not a housekeeping packet";
}
```

- **The bytes must be exactly one container.** Too few or too many
  bytes, a restriction criterion that isn't met, a length field that
  disagrees or a CRC that fails all make the `unpack` fail.
- **Failing gives `nomatch`,** as nothing matching does for `expect`
  and `match`, and an assigned `unpack` gives the same set of values
  they do (see [captures.md](captures.md#the-value-of-an-expect-or-a-match)):
  - when the bytes decode, the bytes, of kind bytes;
  - when they don't, `nomatch`, with the bytes, which
    `call received($r)` gives.

  `timeout` and `eof` can't happen, since `unpack` reads no input.
- **A bare `unpack` that fails** exits with a failure status, giving
  tcs-xtce's reason and the field, as a bare `expect` does when nothing
  matches.
- **Only a decode that succeeds sets parameters.** Every parameter the
  container holds is set, including those of the containers it inherits
  from and includes. One that fails sets none, so `nomatch` never
  leaves parameters half decoded.
- **To choose among containers, use `match` over the value.**

## Matching a value against containers

`match` over a value chooses which container some bytes are, and
decodes them:

```
$raw = expect hex [7e] .{0,512}? hex [7e];
match $raw {
    try($_) ${/SC/Tlm/HK}  { println "temperature " ${/SC/Tlm/Temp}; }
    try($_) ${/SC/Tlm/Evt} { println "event " ${/SC/Tlm/EventId}; }
    try($_) hex [00 00]        { println "keep-alive"; }
    otherwise          { eprintln "unknown packet " $raw; }
}
```

- **A try can be a container or a pattern.** A pattern try works as in
  any `match`. A container try matches if the value decodes as that
  container, with every check XTCE gives, including CRCs and entries
  included under a condition.
- **The whole value must match,** as the matching design's XTCE notes
  require, for patterns and containers alike.
- **The first try that matches wins.** All the bytes are already there,
  so there is no waiting and no longest match: tries are tested in
  order. This differs from a `match` on input, and the difference
  follows from having the whole value.
- **Only the winner's parameters are set.** A container try that fails
  sets nothing, so a failed try can't leave parameters half decoded.
- **An abstract container** matches any container that inherits from
  it, using tcs-xtce's decision tree, as a ground system does to
  classify packets. `container_of($raw)` is not proposed now, but would
  fit as a function.
- **Nothing is consumed,** since the value isn't input.
- **An assigned `match` over a value** gives the same set of values as
  any `match`: the value if a try matched, or `nomatch` and the value.
  `timeout` and `eof` can't happen.

## Functions

One built-in function, in the table of functions that
[conditions.md](conditions.md#where-functions-come-from) describes, and
called with `call` like any other:

- **`xtce_digest()`** gives the 16-byte digest of the mission, as
  tcs-xtce computes it in every language. tcs-xtce's programs send their
  digest first, so the other end can check that both were built from
  the same XTCE. A script can do the same:

  ```
  $digest = call xtce_digest();
  send $digest;
  ```

## Memory

- **Parameters.** Storage for every parameter's current value is
  allocated by `Expectb::new`, sized from its type's encoding. A
  string, binary value or array whose encoding has no maximum size
  can't be sized, so a script that uses one is refused under
  `--mem-alloc=parsing-only`, as allocation.md already proposes for
  XTCE sizes with no maximum.
- **Packing.** `pack` writes into a buffer the size of the largest
  container the script packs, from tcs-xtce's size bounds.
- **Unpacking and matching.** Decoding writes into the parameters'
  storage, and tcs-xtce's run-time codec allocates nothing while it
  decodes or encodes. A try that fails sets nothing, so decoding is
  done into scratch storage the size of the largest container tried,
  and copied when the try wins.
- **A limit, if wanted.** `--max-xtce-memory=size` limits this memory,
  with `K` and `M` suffixes as for `--max-match-memory`. Its default is
  no limit: XTCE memory is mostly set by the mission, not the script, so
  a default limit would refuse whole missions. When a limit is given
  and the script needs more, it is refused when it is parsed, with an
  error giving the size needed, as `--max-match-memory` does. In the
  library, the limit is an `Option`, with `None` for no limit.
- **Finding out what is needed.** `--max-xtce-memory=report` runs with
  no limit and reports the XTCE memory the script uses, once it is
  parsed, as `--max-match-memory=report` does for matching. The amount
  is known exactly then, since every size comes from the mission.
- **Reporting.** `-v` reports this memory with the rest. It isn't
  matching memory, so it doesn't count against `--max-match-memory`.

## Implementation

Part of phase 1 is implemented, for a program that gives libexpectb its
XTCE, as `test/ping-xtce` does: `${...}` names of parameters, read in
expressions and set with `${...} = value;`, `pack` with a block, and
`unpack`, bare and assigned. Beyond this design, a script's own name can
have a container's type, as
[expressions.md](expressions.md#declaring-a-type-and-assigning)
proposes for XTCE types:

```
$request: /ICMP/V4/EchoRequest = { SequenceNumber = $seq; Data = $d; };
send $request;
$reply: /ICMP/V4/EchoReply = expect within 1;
if $reply != nomatch && $reply.Data == $request.Data { ... }
```

- **A block of fields builds one,** as `pack` with a block does.
- **Any other value is checked** to be the container, or one that
  restricts it, and is `nomatch`, with its bytes, if it isn't; checking
  sets no parameter's current value, as `unpack` does.
- **`$v.Field` reads one field** of the value, decoded by the field's
  type, as expressions.md proposes for aggregates.
- **The value is the container's bytes,** sent and matched as any other.
- **`${container}` in a pattern** matches the container's bytes, as
  phase 2 below proposes for a container of fixed size: the bits the
  XTCE fixes, such as its restriction criteria's, exactly, and the
  others as any byte. An `expect` of a container's type with no pattern
  expects the container. An `Xtce` gives each byte's value and mask
  with `pattern()`; tcs-xtce's is found by packing the container with
  its free fields all zeros and then all ones.

It differs from this design in these ways:

- **libexpectb doesn't read XTCE itself.** Rather than taking a
  `Mission`, it takes an `Xtce`, a trait a program implements with an
  XTCE codec, so that libexpectb doesn't depend on tcs-xtce, whose
  run-time codec, tcs-xtce-dynamic, isn't on crates.io yet. A script is
  compiled with `compile_with_xtce()`, which looks its names up, and run
  with `Expectb::set_xtce()`.
- **The expectb command has no `-x` yet,** for the same reason; it will
  once the codec is published.
- **Implemented besides:** relative paths and `space_system`, as above;
  containers in a `try`'s pattern, whose capture then has the
  container's type, which tells containers apart in a `match`;
  enumerations, as their values, strings, as their bytes, and the
  members of aggregates and elements of arrays, named in the path or as
  fields, as `$v.Att.x` and `$v.Arr[2]`.
- **Not yet:** `match` over a value already read (`match $raw { ... }`),
  printing a container's parameters, `xtce_digest()`, and aggregates and
  arrays as whole values.
- **Deferred, with no need for them now:** calibrators, and so `raw`, as
  settled in review below; a calibrated parameter is refused.

## Phases

1. **Framed packets.** `-x`, `Mission`, names, typed values and
   literals, `pack`, `unpack`, `match` over a value, comparing,
   printing and `xtce_digest()`. Packets are found by framing,
   with `expect`, which covers datagrams and framed streams.
2. **Unframed streams.** `expect ${/SC/Tlm/HK};`, which matches a
   container as it arrives, as shorthand for `expect` then `unpack`.
   A container of fixed size compiles into a pattern, as the matching
   design describes for masks and restriction criteria. A container
   sized by a length field needs the counted repetition the matching
   design leaves room for.
3. **The rest,** as scripts need it: XTCE streams and frame
   synchronization, alarms, comparisons with tolerances, calibrators
   and `raw`, and `container_of()`.

These are expectb's phases. What XTCE a script can use also depends on
the run-time codec's phases: its first phase has packets of fixed
shape, and its second adds length fields, CRCs, arrays and aggregates.
A mission using a construct the codec doesn't support yet is refused
when it is read, before the script is parsed, with the construct and
its line.

## Lexing and parsing

- `pack`, `unpack` and `space_system` become keywords (and `raw`, in
  phase 3), and
  `xtce_digest` a built-in function.
- `<`, `<=`, `>` and `>=` become tokens. `<` and `>` were reserved for
  this.
- `${` starts an XTCE path, absolute or relative, which runs to the
  matching `}`.
- A number with an optional `-` is a literal wherever a typed value can
  go. Floats are lexed as they are for `sleep`, and `0x` hex as for CRC
  declarations.
- A try in a `match` over a value can start with `${`, for a container,
  or with a pattern, as now.

## Settled in review

- Calibrators are not supported for now, as there is no need for them
  yet; a mission that uses one is refused when it is read. When they
  come, in phase 3, values a script gives are engineering values, and
  `raw` before a name gives a raw value, which is checked only against
  its encoding.
- XTCE memory has an optional limit, `--max-xtce-memory`, whose default
  is no limit. `report` gives no limit and a report of what is used.
- Relative XTCE paths are allowed, resolved by XTCE's own rules against
  the SpaceSystem `space_system` sets. Every `${...}` is an XTCE name,
  and a script's own names are bare.
- A failed `unpack` gives `nomatch` when it is assigned, as `expect`
  and `match` do, and exits when it is bare.
- `raw` goes before an XTCE name, to read or to write a raw value. It
  is a keyword, not a function, since functions are called with `call`.
