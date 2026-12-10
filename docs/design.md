# Design: expectb

Status: describes expectb as it is built. The other design documents,
listed at the end, go into each part in depth; this one says how the
parts fit together, and records the decisions that belong to no one of
them.

## What expectb is for

expectb holds a conversation over an I/O object, as expect(1) does: a
script sends bytes, expects a reply that matches a pattern, and acts on
what comes back. Its first goal is to match expect(1), so that what an
expect(1) user knows carries over; it adds what expect(1) lacks only
where that is worth a new concept, and keeps simple things simple.

It differs from expect(1) where its purpose does:

- **Bytes, not terminal text.** Patterns, values and sends are bytes, so
  a script can speak a binary protocol as easily as a line-based one.
- **Protocol verification.** A script plays the other end of a protocol
  and checks, exchange by exchange, that an implementation does what
  the protocol requires, failing as soon as it doesn't.
- **Bit-for-bit protocol definitions.** A script may use an XTCE
  document, which specifies each piece of a protocol bit for bit, and
  build, match and read messages by name. See [xtce.md](xtce.html).
- **Bit error injection,** to see how an implementation copes with a
  noisy link, as below.
- **Memory fixed before the run.** Everything a script needs is worked
  out when it is parsed and allocated before it runs. See
  [allocation.md](allocation.html).

## Philosophy

expectb, like the other TCS projects, is developed primarily with and
for Rust. Its executables are all Rust executables; its libraries for C
and C++ and for Python have the full functionality of the Rust library,
because they are simply front-ends to it, each only a bridge from its
language to the Rust library's definitions. So:

- **The Rust crates deliver everything,** the `libexpectb` library and
  the `expectb` command, which is the only executable delivered.
- **The `.deb` and `.rpm` packages** carry the C and C++ library, one
  for both languages, as a runtime package, a development package and,
  on Fedora, a static package.
- **The `expectb` Python package,** for PyPI, carries Python's
  front-end.
- **Nothing is written twice:** what more than one front-end needs
  belongs in the Rust library, and a front-end only converts types and
  calls it.

## How it is built

- **Repositories.** `expectb` holds the build, the tests, the examples
  and these documents, with two submodules: `expectb-cmd`, the
  `expectb` command, and `libexpectb`, the library everything else is
  built on.
- **libexpectb** holds the lexer, the parser (LALRPOP), the resolver,
  which checks names and types and sizes everything, the run time, and
  `xtce::codec`, which reads XTCE documents with tcs-xtce's
  `tcsxtce-parse`, from crates.io. Under it are
  the C library (`capi`, with one header for C and C++) and the Python
  package (`python`), which build on their own, as libraries for other
  languages.
- **A script's life.** Its text is lexed and parsed into commands; the
  resolver looks every name up, checks every type, and works out the
  most memory each value and the matcher can need; then `Expectb` runs
  the commands on an I/O object, allocating nothing it didn't allocate
  at the start. Each language binding parses and runs scripts the same
  way, through the same Rust code. See [bindings.md](bindings.html).

![A script, and optionally an XTCE document, go into libexpectb, which
the expectb command or a Rust, C, C++ or Python program calls. The lexer
and parser make commands, the resolver checks and sizes them, and the run
time sends and expects on an I/O object, with bit errors if config asks
for them, to the software or device under
test.](expectb-overview.svg)

Figure: How expectb runs a script

## I/O objects

An I/O object is what a script talks to: a socket, a terminal, a
program on a pipe or pseudo-terminal, a file, or a file descriptor a
program gives it. Each is written on the command line as a type and its
arguments, as `socket:inet,stream,tcp 127.0.0.1:9999`, and implements
the `Io` trait, reading with a timeout and writing.

An object reads either a stream of bytes or messages. A datagram,
raw or sequenced-packet socket, whether opened by expectb or given as a
descriptor, reads messages: each read gives one message, and each write
sends one. `Input::messages()` says which, and `Input::message_len()`
gives the real length of the last message read, which may be longer
than what fit in the buffer. Error injection depends on the
difference.

## Settings belong to config

Everything that configures a run, such as the timeout, `log_user`, a log
file or a bit error rate, is set with `config`, as in
`config timeout = 5;`, and read back with `$t = config timeout;`.

expect(1) keeps its settings in Tcl variables, such as `timeout` and
`send_slow`, in the same name space as the script's own, so a script
can change a setting by accident by naming a variable of its own the
same way, and a new setting can break a script that already uses its
name. Keeping the settings in `config` keeps all of them out of the
variable name space: `$timeout` in an expectb script is only ever the
script's own variable, and a setting added later can't collide with
anything a script names. It fits the rule that only names the user
defines, or a program passes in, start with `$`, while built-ins are
bare words.

Each setting and its value is checked when the script is parsed, so a
misspelt setting or a value out of range is a syntax error, not a
surprise in the middle of a run.

## Bit error injection

`config input_ber` and `config output_ber` set a bit error rate, the
chance that any one bit is wrong, as a floating-point value from 0, for
none, the default, to 1, such as `1e-6`. They are set apart because a
link's two directions often differ.

- **Messages in.** A message that would hold one or more errors is
  dropped, as a link layer that checks its frames would drop it. The
  chance is 1 − (1 − rate)^bits, over the message's whole length on the
  link: its real length, not the part that fit in the buffer, nor the
  part a pattern matched, plus every protocol's headers and trailers. A dropped message is read and thrown away, and the
  `expect` or `match` waits on, its timeout running.
- **Messages out.** A message that would hold an error isn't sent,
  though the `send` succeeds, as a frame lost on the wire would be.
- **Streams in.** Each bit is flipped with the rate's chance, before the
  bytes are matched or logged.
- **Streams out.** Each bit is flipped with the rate's chance before
  the bytes are sent.

### When it is worth using

Injection shows how software copes with errors that reach it. A
protocol that detects and corrects errors itself, such as TCP, or a
stream over a link that checks its frames, is very unlikely to pass an
undetected, uncorrected error on, so flipping bits in such a stream
tests a case that hardly happens. It suits raw datagrams, protocols
with no checks of their own, and links that don't check their frames.

### The length on the link

An error anywhere in a frame loses the message, so headers and trailers
count as much as the payload. For a 20-byte UDP payload over IPv4 and
Ethernet they are 46 of the 66 bytes. What expectb adds comes from:

| Part | Bytes added | From |
|------|-------------|------|
| UDP | 8 | the socket's protocol |
| IPv4 | 20, with no options assumed | the socket's addresses |
| IPv6 | 40, with no extension headers assumed | the socket's addresses |
| Below IP, on loopback | 0 | the socket's addresses |
| Below IP, otherwise | 18, Ethernet's header and check sequence | assumed |

Table: What expectb adds to the length on the link

- **Raw sockets.** A raw IPv4 socket reads the IP header as part of the
  message, so it isn't added again; nor is it on output if `IP_HDRINCL`
  is set. The protocol over IP is part of the message both ways.
- **Anything else,** such as a Unix-domain socket, adds nothing.
- **`config link_overhead`** gives the bytes below IP when the link isn't
  Ethernet, or when a test over loopback stands in for a real link. It
  replaces that part alone, on any I/O object that carries messages;
  `none`, the default, goes back to the table.

It is one number, not a list of kinds of link, so there is no table of
links to keep up, and expectb never asks for it, so a script runs the
same by hand as it does unattended. The debugging output shows each part
when injection first needs it.

Two things are left out, and make the chance a little low. A datagram too
big for one frame counts one set of headers, not one for each fragment,
but there the payload is nearly all of the length. And the padding
Ethernet adds to a frame of under 64 bytes isn't counted.

### Finding a datagram's real length

On Linux, `recv()` with `MSG_TRUNC` on an Internet datagram, raw, Unix
datagram or sequenced-packet socket returns the datagram's real length
even when the buffer is shorter, while it reads the datagram, as
recv(2) describes. expectb reads every
message that way, so judging a message by its whole length takes no
extra system call: one `recv()` gives both the bytes and the length.

The alternative, peeking at the next datagram's length with
`MSG_PEEK | MSG_TRUNC` and then reading it, would double the system
calls for each datagram read. It would only be needed to size a buffer
before reading, which expectb never does: its buffer is fixed before
the run, and a datagram too long for it is cut short, with a warning
giving the size needed. If a peek-first read is ever needed, for an
I/O object that can't give the length with the read, the doubling is
its cost, and applies only while injection is on.

Other systems differ: not every one gives the real length with
`MSG_TRUNC` on a read. On one that doesn't, the length must come from a
peek first, which doubles the calls, or from a buffer big enough for
any datagram, so that none is cut short.

### Its other costs

- **Off, it costs nothing.** A rate of 0 skips every step.
- **A descriptor's kind is found once.** An `fd` I/O object asks the
  socket its type with `getsockopt(SO_TYPE)` the first time it is needed,
  and remembers it.
- **A socket's headers are found once,** with a few system calls, the
  first time a message is judged, and again after `config link_overhead`.
- **Flipping output takes more writes.** The bits of a stream are
  flipped in a copy, so that the script's values stay as they are and
  nothing is allocated. The copy is made 256 bytes at a time, on the
  stack, so a `send` of more than 256 bytes takes one `write()` for each
  256, instead of one in all.
- **Random numbers are cheap.** The gap to the next bit error is drawn
  from a geometric distribution, so a low rate costs one random number
  for each error, not one for each bit.

### Repeating a run

The errors come from a small random number generator, SplitMix64, kept
in expectb so that it adds no dependency and allocates nothing. Unless
`config ber_seed` sets its seed, a whole number up to 2^53, it is
seeded from the time and the process, so runs differ. With a seed, a
run that reads and writes the same bytes gets the same errors, so a
failure can be reproduced. Setting the seed, or a rate, starts the
stream of errors again.

## The other design documents

- [Matching](matching.html): grep-style patterns, matched by a streaming
  automaton whose memory is fixed when the script is parsed.
- [Allocation](allocation.html): `--mem-alloc=parsing-only`, and
  allocating everything before the run.
- [Typed variables and expressions](expressions.html).
- [Captures and names](captures.html).
- [Conditions and functions](conditions.html).
- [Values from outside the script](script-options.html).
- [XTCE types](xtce.html): bit-for-bit protocol definitions.
- [Language bindings](bindings.html): Rust, C, C++ and Python.
