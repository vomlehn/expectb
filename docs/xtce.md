# Design: XTCE types

Status: largely implemented; [Implementation](#implementation) says
what is and isn't.

XTCE specifies each piece of a protocol bit for bit: the size, encoding,
byte order and position of every field, and the values that tell one
message from another. That precision is what makes it the right
description for expectb, a tool for protocol verification: a script
that names an XTCE container sends and expects exactly the bits the
protocol defines, and the document, not the script, is where they are
written down.

This builds on the XTCE notes of the [matching design](matching.html#looking-ahead-xtce-and-captures),
on [captures and names](captures.html), on [conditions and functions](conditions.html)
and on [no allocation while running](allocation.html). Everything expectb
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
- A document may be UTF-8 or UTF-16, as XML 1.0 has every reader take;
  tcs-xtce finds which from its byte order mark or its XML declaration.
- **Points XTCE leaves open** (undefined, incomplete, ambiguous or
  contradictory) that a document relies on are refused when it is read,
  as tcs-xtce refuses them, each named with the readings it may be
  given. `--resolve-open=issue:reading,...` gives readings, and
  `--match-implementation=departure:implementation,...` reads as another
  implementation does; both are tcs-xtce's own options, passed through
  as they are written, and each may be given more than once.
  `--resolve-open=all:tcsxtce-0` takes the readings tcs-xtce 0 took.
  expectb refuses one reading tcs-xtce offers: `boolean-value:string`,
  which makes a boolean's value the text of its `oneStringValue` or
  `zeroStringValue`. In expectb's scripts a boolean is `true` or
  `false`, so a document with a boolean type needs
  `boolean-value:boolean`; tcs-xtce refuses one by default.
  For the same reason, under `unlisted-enum:accept` a script can't use
  a boolean held in more than one bit, whose raw values other than 0
  and 1 tcs-xtce then keeps as integers; `unlisted-enum:runtime-error`
  refuses such a value when a packet holds it instead.
  Given without `-x`, or with a name tcs-xtce doesn't know, either is a
  usage error. A program gives them to libexpectb as an
  `XtceReadOptions`, and through the C interface to
  `eb_xtce_parse_with()`.
- **A message about a document names it** as it was given (its path, or
  "standard input" for `-x -`) and says where in it the trouble is, as
  `core.xml: 12:5: ...`. Through the C interface, the `eb_status` gives
  the name, the line and the column of the first issue found.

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
  [conditions.md](conditions.html#where-functions-come-from).
- `Expectb::new` checks that its `Mission` is the one the script was
  compiled with, by comparing their digests, so commands can't run
  against a different document from the one they were checked against.

## Names

XTCE names are paths in `${...}`, which
[captures.md](captures.html#names) gives to XTCE: every `${...}` is an
XTCE name, and a script's own names are bare, such as `$reply`.

| Example | Names |
|---|---|
| `${/SC/Tlm/HK}` | a container |
| `${/SC/Cmd/SetMode}` | a meta-command |
| `${/SC/Tlm/Temp}` | a parameter |
| `${/SC/Tlm/Attitude.q[2]}` | a member of an aggregate, an element of an array |
| `${Temp}`, `${Tlm/Temp}`, `${../Cmd/SetMode}` | relative paths: see below |

Table: How names are written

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
([captures.md](captures.html#the-value-of-an-expect-or-a-match)). A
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
- **A value is the value as sent.** A document with calibrators,
  alarms, algorithms or command verifiers is refused: see
  [Active parts](#active-parts).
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
| binary | a hex string: `0x[de ad be ef]` |
| time | a text string in XTCE's form: `"2026-11-26T12:00:00Z"` |

Table: The literals of each type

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
[conditions.md](conditions.html#conditions) kept back was waiting for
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
send 0x[7e] $frame 0x[7e];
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
  assignments, fixed values and CRCs are filled in by the codec, not by
  the script. A packet length field is an ordinary field the script
  sets, as standard XTCE can't mark one as the packet's length.
- **A container that can't be packed,** such as an abstract one, is a
  parse error.

Parameters can also be set outside a `pack`, with the same assignment
as a name: `${/SC/Tlm/Temp} = 21.5;`.

### Active parts

expectb uses only how an XTCE document lays packets out. The parts that
calibrate, monitor or act on values are its active parts, and a document
with any of them is refused when it is read, before the script is
parsed, naming the element and its line and column:

- **Calibrators:** `DefaultCalibrator` and `ContextCalibratorList`.
- **Alarms:** `DefaultAlarm`, `ContextAlarmList` and
  `ParametersToSuspendAlarmsOnSet`.
- **Algorithms:** an `AlgorithmSet`, and the algorithms that can stand
  elsewhere: `CustomAlgorithm`, `DecodingAlgorithm`,
  `EncodingAlgorithm`, `FromBinaryTransformAlgorithm`,
  `InputAlgorithm`, `InvertAlgorithm`, `MathAlgorithm` and
  `ToBinaryTransformAlgorithm`.
- **Command verifiers:** a `VerifierSet`.

These are the elements tcs-xtce calls behaviour, as against structure,
and expectb finds them with tcs-xtce's list, so the two agree; see
"Structure and behaviour" in tcs-xtce's manual. An element only ever
inside one of them, such as an `InputOutputAlgorithm` in an
`AlgorithmSet`, is refused with the element around it.

Calibrators were in scope from 2026-12-04, with a calibrated
parameter's physical value as its value and `.raw` for its value as
sent; they were dropped on 2026-12-15, with the other active parts, as
expectb works at lower protocol layers, which exchange values as they
are sent. expectb uses tcs-xtce built without its behaviour feature,
which refuses these parts too; expectb still finds them first, so that
its message says what to do in expectb rather than naming an option of
tcs-xtce's own program.

## Unpacking: bytes to structure

`unpack` decodes bytes as a container and sets its parameters, with no
I/O:

```
$raw = expect 0x[7e] .{0,512}? 0x[7e];
unpack ${/SC/Tlm/HK} $raw;
println "temperature " ${/SC/Tlm/Temp};

$r = unpack ${/SC/Tlm/HK} $raw;      # assigned: carries on if it fails
if $r == nomatch {
    eprintln "not a housekeeping packet";
}
```

- **The bytes must be exactly one container.** Too few or too many
  bytes, a restriction criterion that isn't met, a size another field
  gives that the bytes don't have, or a CRC that fails all make the
  `unpack` fail.
- **Failing gives `nomatch`,** as nothing matching does for `expect`
  and `match`, and an assigned `unpack` gives the same set of values
  they do (see [captures.md](captures.html#the-value-of-an-expect-or-a-match)):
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
$raw = expect 0x[7e] .{0,512}? 0x[7e];
match $raw {
    try($_) ${/SC/Tlm/HK}  { println "temperature " ${/SC/Tlm/Temp}; }
    try($_) ${/SC/Tlm/Evt} { println "event " ${/SC/Tlm/EventId}; }
    try($_) 0x[00 00]        { println "keep-alive"; }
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

Dropped in review: there are no two systems sharing an XTCE document
with an expectb script for it to check, so there is no need for it.
What follows is kept as the design, should that change.

One built-in function, in the table of functions that
[conditions.md](conditions.html#where-functions-come-from) describes, and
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
[expressions.md](expressions.html#declaring-a-type-and-assigning)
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
  its free fields all zeros, then all ones, then 62 times with values
  drawn at random from a fixed seed, so that a field the codec works
  out from the others, as a CRC, checksum or parity bit, is seen to be
  free: a bit of one agrees in every packing only by a chance of one in
  2^63. A boolean is packed with its raw values, as any value but 0 is
  true, and a float with all its bits. A container whose size a field
  gives has no pattern, and the error names the field.
- **`^ ${C}`** is the container too, so that its capture has the
  container's type. A pattern searches unless it starts with `^`, as in
  expect(1), so packets back to back on a stream are matched with
  `^ ${C}`: otherwise a `match` whose first `try` matches a later packet
  takes it, and those before it are lost. This is kept, for parity with
  expect(1), but a `match` with more than one container `try`, any of
  them without `^`, is warned of when the script is parsed.

It differs from this design in these ways:

- **A script takes an `Xtce`, not a `Mission`.** `Xtce` is a trait,
  which libexpectb's `Codec`, made from an `XtceDoc`, implements with
  tcsxtce-parse's run-time codec; a program may implement it
  with another codec. A script is compiled with `compile_with_xtce()`,
  which looks its names up, and run with `Expectb::set_xtce()`.
- **The expectb command has `-x` and `--xtce`,** as above, reading the
  documents with libexpectb's `XtceDoc`. libexpectb takes
  tcsxtce-parse from crates.io.
- **Implemented besides:** relative paths and `space_system`, as above;
  containers in a `try`'s pattern, whose capture then has the
  container's type, which tells containers apart in a `match`;
  enumerations, as their values, strings, as their bytes, and the
  members of aggregates and elements of arrays, named in the path or as
  fields, as `$v.Att.x` and `$v.Arr[2]`.
- **Printing a container's fields:** a value of a container's type,
  printed on its own, shows its fields, as
  `EchoReply { Type: 0, Code: 0, ... }`.
- **Arrays and aggregates whole:** an array of numbers of one type and a
  fixed size is an array value, read, set and given to a field whole,
  as `${/T/Arr} = [3, 4, 5];` and `{ Arr = $a; }`. An aggregate is set
  whole by its members, as `${/T/Att} = { x = 1; y = 2; };` or
  `{ Att = { x = 1; y = 2; }; }`, and printed whole, as `{ x: 1, y: 2 }`,
  but isn't otherwise a value, as expectb has no record type. Arrays of
  more than one dimension, of a size another value gives, or of anything
  but numbers aren't values whole.
- **From C, C++ and Python,** as from Rust: the program gives the
  document's text, which the crate `libexpectb/xtce` reads and resolves
  with tcs-xtce, and the result is given to the script parser. Giving
  none says the script has no XTCE, and any `${...}` in it is an error.
- **Parameter types for a script's own names,** as
  [expressions.md](expressions.html#declaring-a-type-and-assigning)
  proposes: `$c: /SC/Tlm/CountType = 42;` and `$t = $c as
  /SC/Tlm/TempType;`. An `Xtce` looks the type up with
  `parameter_type()`, giving the built-in type a value of it is held as,
  an integer of 1 to 64 bits as the smallest of 8, 16, 32 and 64 that
  holds it, so an 11-bit APID is a `u16be`,
  and checks each value with `check_value()`; libexpectb's `Codec` does both
  with tcsxtce-parse's `parameter_type`, `value_types` and `encode`, the
  room encoding needs made when the type is looked up, so checking
  allocates nothing.
- **Containers whose size varies** are matched by their prefix, the rest
  of a packet then read as tcsxtce-parse's `measure` says, as
  [varying-containers.md](varying-containers.html) describes.
- **Not yet:** `match` over a value already read (`match $raw { ... }`),
  which is left for later, as an assignment, `$p: C = $raw;`, already
  checks bytes to be a container.
- **A received packet's length field and CRC or checksum fields** are
  read as any other, as `$p.Length` and `$p.Crc`, once tcs-xtce's PR #35
  is merged; a field that gives another's size or count, as a note's
  length, still has no value after `unpack`.
- **A packet that doesn't decode** is `nomatch` under the default
  `--mem-alloc=parsing-only`, allocating nothing: tcsxtce-parse's error
  holds the field's number, whose name libexpectb's `Codec` looks up in the
  mission, as
  [allocation.md](allocation.html#errors-a-run-goes-on-after) describes.
  In a `match`, such a packet doesn't run its `try`: its bytes are
  taken, and `otherwise` runs with them.
- **Dropped:** `xtce_digest()`, as there are no two systems sharing an
  XTCE document with an expectb script for it to check.

## Phases

1. **Framed packets.** `-x`, `Mission`, names, typed values and
   literals, `pack`, `unpack`, `match` over a value, comparing,
   printing. Packets are found by framing,
   with `expect`, which covers datagrams and framed streams.
2. **Unframed streams.** `expect ${/SC/Tlm/HK};`, which matches a
   container as it arrives, as shorthand for `expect` then `unpack`.
   A container of fixed size compiles into a pattern, as the matching
   design describes for masks and restriction criteria. A container
   sized by a length field needs the counted repetition the matching
   design leaves room for.
3. **The rest,** as scripts need it: XTCE streams and frame
   synchronization, comparisons with tolerances, and `container_of()`.

These are expectb's phases. What XTCE a script can use also depends on
the run-time codec's phases: its first phase has packets of fixed
shape, and its second adds length fields, CRCs, arrays and aggregates.
A mission using a construct the codec doesn't support yet is refused
when it is read, before the script is parsed, with the construct and
its line.

## Lexing and parsing

- `pack`, `unpack` and `space_system` become keywords.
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

- Calibrators, and so `raw`, aren't needed, as expectb works at lower
  protocol layers, which don't exchange physical values, and that is
  expected to hold for the foreseeable future. They were brought in on
  2026-12-04 and dropped again on 2026-12-15, when a document with any
  active part (a calibrator, alarm, algorithm or command verifier) came
  to be refused: see [Active parts](#active-parts).
- XTCE memory has an optional limit, `--max-xtce-memory`, whose default
  is no limit. `report` gives no limit and a report of what is used.
- Relative XTCE paths are allowed, resolved by XTCE's own rules against
  the SpaceSystem `space_system` sets. Every `${...}` is an XTCE name,
  and a script's own names are bare.
- A failed `unpack` gives `nomatch` when it is assigned, as `expect`
  and `match` do, and exits when it is bare.
- `xtce_digest()` is dropped: there are no two systems sharing an XTCE
  document with an expectb script for it to check.
