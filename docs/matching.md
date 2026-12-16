# Design: grep-style matching with a fixed input buffer

Status: accepted and implemented.

This document gives the reasons for the design. How matching works, as
a script writer needs to know it, will be described in the expectb(1)
man page, in a section of its own, MATCHING, after COMMAND FILES. That
section is written along with the code.

## Goals

1. Give the patterns of `expect` and `try` the operators of POSIX
   extended regular expressions (`grep -E`): alternation, grouping,
   repetition and "any byte".
2. Fix all the memory a script needs for matching while the script is
   parsed, so it can be allocated before the script runs and nothing is
   allocated while it runs.
3. Keep existing scripts working. Today a pattern is a sequence of hex
   bytes, which may have masks, and text strings. That stays valid
   syntax and means the same thing.
4. Where a choice has to be made, do what expect(1) does, as closely as
   matching bytes as they arrive allows. The way it is done can differ;
   what a script sees should not.

The second goal shapes the rest of this design. With unbounded `*` and
`+`, nobody can know at parse time how long a match might be, so
expectb can't keep the bytes of a possible match around until it
decides. Instead the matcher is a streaming automaton: it looks at each
byte once, as the byte arrives, and the bytes it has looked at are
thrown away when it decides.

## Syntax

The operators go between the atoms that already exist, the hex string
`[...]` and the text string `"..."`. They are not packed into a new
kind of regular-expression string. The grammar for a pattern, which is
used by both `expect` and `try`, is:

```
pattern    := alternative ( "|" alternative )*
alternative:= quantified*
quantified := atom quantifier?
atom       := "[" hexbyte* "]"
            | text-string
            | "."
            | "$"
            | "(" pattern ")"
quantifier := ( "*" | "+" | "?" | "{n}" | "{n,}" | "{n,m}" ) "?"?
hexbyte    := hh            exactly the byte hh
            | hh:mm         a byte that equals hh in the bits set in mm
            | lo-hi         a byte from lo to hi, inclusive
```

| Operator | Meaning |
|---|---|
| `a b` | `a` followed by `b` |
| `a \| b` | `a` or `b` |
| `( a )` | grouping |
| `.` | any one byte |
| `$` | the end of the input that has arrived so far, as in expect(1) |
| `a*` | `a` zero or more times |
| `a+` | `a` one or more times |
| `a?` | `a` zero times or once |
| `a{n}` | `a` exactly `n` times |
| `a{n,}` | `a` at least `n` times |
| `a{n,m}` | `a` from `n` to `m` times |
| `a*?`, `a+?`, `a??`, `a{n,m}?`, ... | lazy forms: as few times as will do |

Table: The pattern operators

Examples:

```
# STX, then "ok" or an error byte e0 to ef, then two bytes of anything,
# then ETX
expect 0x[02] ( "ok" | 0x[e0:f0] ) .{2} 0x[03];

match {
    # A status reply: anything up to and including the first CR LF
    try($_) 0x[10:f0] .*? 0x[0d 0a] { println "status"; }
    # "ERR" and one or more ASCII digits
    try($_) "ERR" 0x[30-39]+ { println "error"; }
}
```

### Differences from grep

- **A quantifier applies to the whole atom before it.** That atom may
  be a whole hex or text string: `"ab"*` repeats `ab`, and
  `0x[01 02]{3}` repeats the pair. In grep, `ab*` repeats only `b`. To
  repeat one byte of a string, split the string: `0x[01] 0x[02]*`.
- **There are no bracket expressions.** `[` belongs to byte strings,
  `0x[..]`, `0d[..]` and `0b[..]`. A set of bytes is a range (`0x[30-39]`), a mask (`0x[a0:f0]`), or
  an alternation of those (`( 0x[30-39] | 0x[41-46] )`).
- **A pattern is searched for, `^` anchors it, and `$` is the end of
  what has arrived.** As in expect(1), a pattern matches anywhere in the
  input not yet consumed, and its match that starts first wins; `^`
  anchors it at the first unconsumed byte instead, so it can fail as
  soon as a byte doesn't fit. A capture is the match itself, as
  expect(1)'s `$expect_out(0,string)`, not what was skipped before it.
  (An earlier version anchored every pattern, and searching took `.*?`
  in front, which made the skipped bytes part of every capture.) `$`
  means what it means in expect(1): see
  [The end of what has arrived](#the-end-of-what-has-arrived).
  The matcher searches by starting a new thread of each horn that isn't
  anchored, and hasn't matched yet, after every byte, behind the horn's
  others, and each thread records where its match started. A capture
  is kept in a window of the newest bytes, as long as the longest match
  plus a read, so however much is skipped, it costs no more memory.
- **The lazy quantifiers come from Perl and PCRE, not POSIX.** The
  reason is under [Lazy quantifiers](#why-lazy-quantifiers).
- **There are no back-references.** ERE has none either. They would
  need the matched bytes to be kept, which this design rules out.
- **An empty alternative is a syntax error**, as it is in POSIX: write
  `"a"?`, not `( "a" | )`, and `( )` is an error too. A wholly empty
  pattern, as in `expect;`, is still allowed, as it is today.

### Lexing

The scanner is hand-written, in `libexpectb/src/lexer.rs`, and a few
characters need care:

- `{` followed directly by a digit is scanned as one `Repeat(n, m)`
  token, up to and including its `}`. `{` with a space or anything else
  after it is still the brace that opens a block. So in
  `try($_) 0x[01]{2} { ... }` there is no clash for the LALR(1) parser.
- `*?`, `+?`, `??` and `{n,m}?` are each scanned as a single token.
- `.` is the any-byte operator unless a digit follows it. In that case
  it still starts a number, as in `sleep .5`.
- `+` or `-` followed directly by a digit or `.` still starts a number,
  as today. Numbers only follow `sleep`, so `0x[30-39]+` does nothing
  surprising, but `"a"+5` is a syntax error, not `"a"+ 5`.
- Inside a hex string, `lo-hi` is a new form beside `hh` and `hh:mm`.
  The form `lo-hi:mm` is not allowed.
- `$` followed directly by a letter, a digit, `_` or `{` starts a name,
  as in [captures.md](captures.html#names). Any other `$` in a pattern is
  the end anchor, so `"#" " " $;` ends with the anchor, and `$prompt` is
  a name. Inside a text string, `$` is just a character, as now.

## Semantics

### Matching one pattern

A pattern is compiled into a Thompson program. That program is run by a
Pike VM: a set of threads, each at one instruction of the program, all
advanced together by each new input byte. The threads are kept in
priority order, and that order gives the leftmost-first rules of Perl
and RE2:

- An earlier alternative has priority over a later one.
- A greedy repetition prefers to go round once more. A lazy one prefers
  to stop.
- When a thread reaches the end of the pattern, the match it has found
  is recorded. Every thread with lower priority in the same pattern is
  then dropped, because none of them could give a match that is
  preferred. Threads with higher priority keep running, because they
  may still find a match that is preferred to this one. If they do,
  that match replaces the recorded one.

A pattern is **decided** when none of its threads is left. Its result
is the match it recorded, if it recorded one.

### The end of what has arrived

expect(1) matches a pattern against everything it has read so far, and
a regular expression's `$` matches at the end of that. A shell prompt
is matched with it, as in the expect(1) man page's
`-re "(%|#|\\$) $"`: the prompt has to be the last thing that arrived,
so a `$ ` in the middle of a login banner doesn't match, but the one the
shell is waiting after does. expectb's `$` is the same:

```
$prompt = pattern ( "%" | "#" | "$" ) " " $;
expect .*? $prompt;
```

- **`$` matches at the end of the input that has arrived,** with no
  byte after it yet. It takes no byte of its own.
- **It is checked when the command decides,** at the end of each read
  (see [Matching several patterns](#matching-several-patterns)). A
  thread that has reached `$` waits there. If the read ends with no byte
  after it, `$` matches, and the thread goes on. If another byte
  arrives in the same read, the thread fails, as expect(1)'s `$` fails
  when more follows in its buffer.
- **Later reads.** A thread that matched `$` at the end of one read has
  matched, and the command decides then. So, as in expect(1), `$` means
  the end of what had arrived when the command decided, and what
  arrives later belongs to the next command.
- **For a datagram,** the end of what has arrived is the end of the
  datagram.
- **After `$`, nothing more can match** that takes a byte, as in
  expect(1): `$ "x"` can never match. It is allowed, as it is in a
  regular expression.
- **Memory.** `$` is one instruction in the program.

So expectb's prompt matching gives what expect(1)'s does, with the
proviso expect(1) has too: what has arrived depends on how the other
end's output was split into reads. A prompt is usually the last thing
sent before the other end waits, so it ends a read.

### Matching several patterns

`match` compiles all of its `try` patterns, its horns, into one
program, in the order they are written. Priority between threads only
counts inside a horn: one horn's match never drops another horn's
threads.

**The first try that matches wins,** as in expect(1). expect(1) tests
its patterns, in the order they are written, against everything it has
read so far, each time more arrives, and the first pattern that matches
wins. expectb does the same while matching as the bytes arrive:

- **A command decides at the end of each read,** after the bytes that
  read gave have all been fed to the program, and before the first
  read, on any input left by the command before. If any horn has
  recorded a match by then, the first horn in the order written that
  has one wins. If none has, the command reads more.
- **It also decides as soon as every horn is decided,** with no thread
  left in any of them, without waiting for the end of the read; and
  when it is cut short, by the timeout, by the end of the input or by
  `--max-retries`. Either way the first horn with a recorded match
  wins.
- **The winner's match is the one its priorities give, over what has
  arrived.** A greedy repetition still running at the end of a read
  stops there, taking everything up to the end of the read that its
  pattern allows, as a greedy regular expression in expect(1) takes all
  of expect(1)'s buffer. A lazy one stops at its first match, as
  before.
- **If no horn recorded a match,** the command gives `nomatch`,
  `timeout` or `eof` (see
  [captures.md](captures.html#the-value-of-an-expect-or-a-match)), and
  `otherwise` runs if there is one.

`expect` is the same with one horn. If that horn records no match,
`expect` fails, as today: with a mismatch error if the horn was
decided, or a timeout error if it was cut short.

This replaces the rule this design first had, that the longest match
wins once every horn is decided. That rule waited for the timeout
whenever one try was still looking after another had matched, as at a
prompt.

**What arrives together decides together.** As in expect(1), which
pattern wins can depend on how the input is split into reads: if
`busy` and `connected` arrive in one read, the first of their tries
listed wins; if they arrive in two, the one in the first read does.
A script that needs one outcome whatever the reads, matches lines,
anchored at their start, as the expect-man examples do, or uses lazy
repetitions, which stop at their first match.

### What is consumed

When a command is decided, it consumes the input up to the end of the
winner's match, and no further, as expect(1) does: what comes after the
match is left for the next command, even when another try had looked
at it. With `abcdefgh\n` and `expect .*? "cd";`, `abcd` is consumed and
`efgh\n` is left, as in expect(1)'s own example.

This still needs no buffering beyond one read. A command decides at
the latest at the end of the read in which its first match appeared,
so the winner's match always ends in the current read, and what follows
it is still in the input buffer. Bytes from earlier reads that were
looked at and didn't decide the command are no longer in the buffer;
none of them can be after the winner's match.

When nothing matched, `nomatch` consumes every byte that some thread
advanced over, up to the byte that made the last one fail, which is
left; and `timeout` and `eof` consume what was read. This is what their
bytes, given by `call received(...)`, are.

On an I/O object that reads messages, such as a datagram socket, each
read is one packet, and a command ends with it: whether it matched or
not, the rest of the datagram is dropped, so the next command starts at
the next datagram rather than partway into this one, as an XTCE
container's match always takes a whole datagram. One pattern checks a
whole datagram; ending it with `$` checks that nothing follows the
match. A command that peeks leaves the datagram whole.

This replaces the rule this design first had, that a command consumes
every byte any thread advanced over, including bytes after the
winner's match.

### Why lazy quantifiers

expectb reads a stream with no end it can see. With the rule above, a
greedy `.* 0x[0d 0a]` takes everything up to the last CR LF in the read
where it first matches, as a greedy regular expression does in
expect(1). That is sometimes wanted, and when it is, it now works
without waiting for the timeout. A lazy `.*? 0x[0d 0a]` stops at the
first CR LF, which is what a line-by-line protocol usually wants, and
which doesn't depend on how the input was split into reads.

The warning this design first gave, for a greedy unbounded repetition
whose body matches every byte, such as `.*`, is no longer needed: such
a pattern no longer waits for the timeout, so it goes.

## Memory

All of this is fixed by the time the script has been parsed, and is
allocated by `Expectb::new` before the first command runs.

**Input buffer: one read.** The matcher looks at each byte as it
arrives, so unmatched input never builds up:

- A read only happens when every byte already buffered has been fed to
  the matcher.
- When a command is decided partway through a read, the rest of that
  read stays in the buffer for the next command.
- The buffer is therefore never more than one read long. How long a
  read is, is covered under
  [The size of a read](#the-size-of-a-read-for-streams-and-datagrams).

**Thread lists: a fixed size for each program.**

- A Pike VM needs two thread lists, the current one and the next.
- Each list is a sparse set with room for every instruction of the
  program. Following splits and jumps uses a stack with room for two
  entries for each instruction.
- The parser records the size of the largest program in the script.
  Only one command runs at a time, so a single pair of lists of that
  size serves every command.
- The record of each horn's match is sized from the largest number of
  horns in any `match`.

**Counted repetition: copied.**

- `a{n,m}` is compiled into `n` copies of `a`, followed by `m - n`
  optional copies.
- `a{n,}` is compiled into `n` copies followed by `a*`.
- How much memory this may take is limited by an option. See the next
  section.

### Limiting the matcher's memory

Counted repetition means a short pattern can need a lot of memory.
`("abcd"{100}){100}` is about 40,000 instructions, and a typo such as
`{1000000}` is far more. So the most memory the matcher may use is
given when the parse starts, and a script that needs more is rejected
before anything is allocated or any I/O object is opened.

- **Option.** `--max-match-memory size` sets the limit, in bytes, with
  an optional `K` or `M` suffix. The default is `64K`. The
  parser is given the limit before it starts.
- **What it covers.** Everything the matcher allocates:
  - every command's compiled program (these add up across the script);
  - the two thread lists, the closure stack and the record of each
    horn's match (one set, sized from the largest command);
  - the diagnostic tail;
  - later, capture storage.

  The input buffer is not included. It is sized separately, as
  described under
  [The size of a read](#the-size-of-a-read-for-streams-and-datagrams).
- **The sizes are exact.** A program's size is worked out from the
  pattern tree by arithmetic before any compiling happens: for example,
  `size(a{n,m})` is about `m × size(a)`, plus a split for each optional
  copy. The figures this reports are exact amounts, not estimates.
  Working them out takes no allocation, so even a `{1000000}` typo is
  cheap to reject.
- **When the limit is too small.** The parse goes on to the end of the
  script, totting up sizes without compiling, so that the error gives
  the full amount needed, not just the first command over the limit. It
  also names the command that needs the most:

  ```
  matching needs 1160348 bytes, more than --max-match-memory 65536; the
  largest command is the expect at line 2, with 20001 instructions
  ```

- **When the limit is big enough.** With `-v`, expectb prints how much
  it allocated and which command was the largest, so the limit can be
  cut to fit on later runs. `-n -v` gives the same report without
  opening the I/O object or running anything:

  ```
  expectb: matching uses 492 bytes of --max-match-memory 65536; the
  largest command is the expect at line 1, with 6 instructions
  ```

#### How much memory scripts need

The matcher's memory is made up of four parts:

| Part | Cost |
|---|---|
| Compiled programs, every command added together | 12 bytes per instruction |
| The two thread lists, with where each thread's match started, and the closure stack, sized from the largest command | 40 bytes per instruction, plus 4 |
| The record of each horn's match, its start and end, sized from the largest `match` | 24 bytes per horn |
| The diagnostic tail | 256 bytes |

Table: The parts of the matcher's memory

Each byte of a hex or text string is one instruction, and so is `.`.
`*` and `*?` add two more, and `+` and `?` add one. A horn's end is
one instruction. `{n,m}` costs `m` copies of its body.

**1. `examples/mask-sock`, as it was then.** This script has four `expect`
commands and one `match` with two horns, all short masked bytes.

- Programs: 21 instructions, 252 bytes, each pattern anchored with `^`.
- Thread lists: the largest command has 6 instructions, 244 bytes.
- Horn records: 2 horns, 48 bytes.
- Tail: 256 bytes.
- **Total: 800 bytes.**

**2. A text protocol (SMTP-like).** The script has 20 commands like
`expect "220 " .*? 0x[0d 0a];`, at 10 instructions each. It also has 5
`match` commands, each with three horns like `try($_) "250" .*? 0x[0d 0a]`
and `try($_) "4" 0x[30-39]{2} .*? 0x[0d 0a]`, at 27 instructions each.

- Programs: 335 instructions, 4020 bytes.
- Thread lists: the largest command has 27 instructions, 1084 bytes.
- Horn records: 3 horns, 72 bytes.
- Tail: 256 bytes.
- **Total: 5432 bytes, about 5.3K.**

**3. Binary 1024-byte frames.** Each frame is matched as
`0x[1a cf fc 1d] [nn] .{1019}`, which is 1025 instructions. The script has
one `match` that tells 8 frame types apart, and 10 `expect` commands for
single frames.

- Programs: 18450 instructions, 221400 bytes.
- Thread lists: the largest command, the `match`, has 8200
  instructions, 328004 bytes.
- Horn records: 8 horns, 192 bytes.
- Tail: 256 bytes.
- **Total: 549852 bytes, about 537K.**

For comparison, a typo such as `.{1000000}` comes to about 34M.

The three totals are checked by `test_match_memory_examples` in
`expectb-cmd/src/main.rs`.

The default is `64K`. That runs the first two examples with room to
spare and catches typos. A script like the third has to ask for more,
with `--max-match-memory 409K` or more, and the parse error gives that
figure exactly. Counted repetition of `.` is what makes the third
example big. A later optimisation could compile `.{n}` into one
counting instruction, but it isn't needed to start with.

**Diagnostics: a fixed tail.** Today the mismatch and timeout errors
print all the unmatched input. Now that input has been thrown away, so
the matcher keeps a ring of the last 256 bytes it looked at instead,
and the errors print that.

### The size of a read, for streams and datagrams

How big a read must be depends on the kind of I/O object:

- **Streams** (`stream`, TCP) carry no message boundaries. A read of
  any size is correct: a short read just means more reads. The size
  only trades the number of system calls against memory, so a stream
  needs no maximum, only a default.
- **Datagrams** (`dgram`, UDP, and the other message-based sockets) are
  different. Each `recv` returns one whole datagram, and if the buffer
  is shorter than the datagram, the kernel throws the rest away. So a
  datagram buffer must be at least as big as the biggest datagram the
  peer may send. This is a problem today as well: a UDP datagram over
  4096 bytes is cut short, and expectb doesn't say so.

So the proposal is:

- The size of a read depends on the kind of I/O object. Each object
  reports its own default: 4096 bytes for a stream, and 65536 bytes for
  a datagram socket. 65536 is enough for any UDP datagram short of an
  IPv6 jumbogram.
- `--max-buffer` sets the size explicitly, to save memory when the
  datagrams are known to be small.
- A datagram socket reads with `MSG_TRUNC`, which makes Linux return the
  datagram's real length. A datagram longer than the buffer is then
  reported, not damaged silently. The report is a warning on stderr,
  and the script carries on with the bytes that fitted. The warning
  gives the size to ask for:

  ```
  expectb: warning: a 9000-byte datagram was cut to 4096 bytes; use
  --max-buffer 9000 or more to receive it whole
  ```
- The `InputBufferFull` error goes away, because unmatched input can no
  longer build up.

A match may still run across datagrams: as now, the bytes of each
datagram simply follow those of the one before.

## Implementation outline

| File | Change |
|---|---|
| `libexpectb/src/pattern.rs` (new) | The pattern syntax tree, `Pattern` and `ByteAtom`, and its `Display`, which writes a pattern back in script syntax for `-v` and error messages |
| `libexpectb/src/nfa.rs` (new) | Compiles patterns into a Thompson program, using the instructions `Byte`, `Any`, `Split`, `Jmp` and `Match(horn)`, and reports the program's size |
| `libexpectb/src/matcher.rs` (new) | The Pike VM. Its thread lists are allocated once. `step(byte)` and `finish()` give the winning horn and the count of bytes consumed |
| `libexpectb/src/buffer.rs` | The fixed input buffer, with head and tail indices |
| `libexpectb/src/lib.rs`, `cmd.rs` | `Expect` and `Match` drive the matcher. This replaces `read_until` and `consume` |
| `libexpectb/src/expect.rs` | Replaced by the three new modules |
| `expectb-cmd/src/lexer.rs`, `parser.lalrpop` | The new tokens and grammar, with the largest program and horn counts recorded for `Expectb::new` |
| `expectb-cmd/docs/expectb.1`, `libexpectb/docs/libexpectb.3` | The operators, the disposal rule, and the regenerated syntax |

Table: The files that change

## Looking ahead: XTCE and captures

Describing data structures with XTCE will need *captures*: matched
bytes saved under a name, to be printed, sent back or decoded later.
Their design is in [captures.md](captures.html). A capture is always the
whole match of an `expect`, bound with `$name =`, or of a `try`, bound
with `try($name)`, and there
are no capture groups, so patterns add no structure of their own: XTCE
is the only source of hierarchy. A captured match is kept whole, so its
storage is sized from the pattern's longest match, or, for a pattern
with none, from the command's `max n` or the default `match_max`,
keeping the newest bytes.

Fixed XTCE fields would compile into byte atoms with masks, and XTCE
restriction criteria into literal or masked bytes, so they fit the
pattern tree above with no change. Fields whose size comes from a
length field earlier in the message don't fit a pure automaton. They
are left for the XTCE study, which will be a separate document written
once this design is settled.

### Two levels: recognising bytes, then decoding them

Ground systems work in two steps: first they find a whole packet in the
byte stream, then they decode it into parameters. expectb would do the
same, with the two steps kept apart in the syntax:

| Command | Level | What it does |
|---|---|---|
| `send`, `expect` | bytes | as now: send bytes, or match and capture them |
| `pack` | structure | encode a container from current parameter values into bytes, with no I/O |
| `unpack` | structure | decode bytes into a container's parameters, with no I/O |
| `match` over a value | structure | choose which container some bytes are, and decode them |

Table: The two levels of matching

```
$frame = pack ${/SC/Cmd/Reset};          # parameter values -> bytes
send 0x[7e] $frame 0x[7e];
$raw = expect 0x[7e] .{0,512}? 0x[7e];       # recognise by framing alone
unpack ${/SC/Tlm/HK} $raw;               # bytes -> parameters

match $raw {                             # or choose among containers
    try($_) container ${/SC/Tlm/HK}  { ... }
    try($_) container ${/SC/Tlm/Evt} { ... }
    otherwise { println "unknown packet " $raw; }
}
```

(The `container` keyword is only for illustration.)

- **`send` and `expect` stay about bytes, and `pack` and `unpack` about
  structure.** The two levels are explicit, so neither command takes on
  a second set of rules. Byte order, bit order and signedness
  all belong to `pack` and `unpack`; the matcher stays
  byte-based.
- **Sending is the simpler direction.** Everything `pack` needs is
  already in the parameters. Recognising is harder, because the bytes
  arrive over time.
- **Layered protocols are repeated `unpack`.** A payload decoded from
  one container, such as a UDP datagram or a frame inside a frame, can
  be unpacked again as another.
- **`match` over a value** takes a value instead of the input stream.
  Its tries name containers, and the winner's parameters are decoded.
  A try must match the *whole* value, not just its beginning, so a
  short pattern can't match a longer value by matching its start.
  All the bytes are already present, so:
  - checks a pattern can't express, such as a CRC, or entries included
    only under a condition, are applied before a try wins, so a try
    never wins and then fails a check;
  - nothing is consumed, so containers that are prefixes of each
    other can't lose bytes of the next packet.

  It also keeps the streaming matcher simple: it only has to find
  frames.
- **Failure.** A plain `unpack` of bytes that don't fit the container
  fails the script, as a failed `expect` does. A script that wants to
  recover uses `match` over the value, with an `otherwise`.
- **Parameters live in the reserved namespace.** Decoding sets XTCE
  parameters, named by their absolute paths `${/...}`. The script's own
  names stay relative and block-scoped, and fields are never named
  under a capture, as `$pkt/SeqCount` would be.
- **Shorthand can come later.** `send container X` and
  `expect container X` could be added as shorthand for `pack` then
  `send`, and for `expect` then `unpack`. They wouldn't be primitives.

Protocols that don't frame their packets still need a container
compiled into a streaming pattern, so that `expect` knows when the
whole container has been read. That is where the harder cases below
remain, but it becomes the less common case.

### What makes XTCE hard, and what it asks of the matcher

These are the problems the XTCE study must solve. Next to each is what
it means for the matching design, so that nothing decided here gets in
the way.

- **Access to structures and their elements.** A script must name
  containers and their parameters, for example by SpaceSystem path, as
  in `/Spacecraft/Telemetry/SeqCount`. It must also say what a name
  means in `expect` (match it, and capture its value), in `send` (build
  it from values) and in `print`. expectb has no variables today, so
  this brings in names, a scope and a lifetime for captured values. The
  storage for each value is fixed by its encoding's size, so it still
  fits a buffer fixed at parse time. *For the matcher:* captures, as
  above.
- **Endianness.** XTCE gives each encoding a byte order, and sometimes
  a bit order. A value constraint on a multi-byte field, such as
  `SeqCount == 5` on a little-endian 16-bit field, compiles into the
  bytes `0x[05 00]`. A range, such as `100 <= SeqCount <= 300`, does not
  fit one mask. It has to be split into a short alternation of byte
  ranges, which is the method regex engines use for UTF-8 ranges. The
  byte order sets the order of the pieces. *For the matcher:* nothing
  new, but a range on a wide field makes the program bigger, which
  bears on the memory limit.
- **Bit fields and padding.** XTCE places fields in bits, not bytes:
  for example, the 3-bit version, 1-bit type and 11-bit APID of a CCSDS
  primary header. Fields may also be placed by offset or after the
  previous entry, with gaps between them. A field inside one byte is
  exactly a masked byte. A field that crosses a byte boundary becomes
  masks on each byte it touches. Padding becomes `0x[00:00]`, or a
  partial mask. *For the matcher:* the masks already cover this.
  Combining several constraints on one byte (`0x[a0:f0]` and `0x[05:0f]`
  into `0x[a5:ff]`) belongs in the compiler.
- **Matching input to a container.** XTCE picks a container through
  inheritance and restriction criteria. That is a decision tree, and it
  compiles naturally into the horns of a `match`, one horn for each
  concrete container. The harder cases aren't regular:
  - a length taken from an earlier field, such as the CCSDS packet
    length;
  - repeat counts given by a dynamic value;
  - entries included only under a condition;
  - strings that end with a terminator or start with a length.

  With framed input, `match` over a value avoids these in the matcher.
  For unframed input, the matcher would need one extension beyond
  regular expressions. A captured value would set a counter, and a counted
  repetition would read it. The bound on the counter comes from the
  size of its field (a 16-bit length means at most 65536). So the
  streaming matcher can skip that many bytes without buffering them,
  and only captured bytes need storage. The matcher should leave room
  for counters of that kind, even though it won't have them at first.
- **Raw and engineering values.** Calibrators convert raw values into
  engineering units. Constraints written in engineering units would
  have to be inverted to give raw bytes, which is only simple for
  linear calibrators. The proposal is to match on raw values, and
  leave engineering units to printing. Settled 2026-12-15: there are no
  engineering units, as a document with calibrators is refused.

## Settled in review

- Error messages print a tail of the last 256 bytes looked at.
- An empty alternative is a syntax error.
- ~~A pattern that can only finish by being cut short draws a warning
  when the script is parsed.~~ Withdrawn: with the first try that
  matches deciding at the end of each read, such a pattern no longer
  waits for the timeout.
- The first try that matches wins, tried in the order written, at the
  end of each read, as in expect(1). A command consumes up to the end
  of the winner's match and leaves the rest. These replace the earlier
  rules that the longest match wins and that every byte looked at is
  consumed. Both are implemented, and the warning is gone.
- How matching works is described in a MATCHING section of expectb(1).
- `$` in a pattern is the end of the input that has arrived so far, as
  in expect(1), so a prompt can be matched as expect(1) matches it. This is
  implemented.
- The matcher's memory is capped by `--max-match-memory`, given when the
  parse starts. If the cap is too small, the parse error gives the
  exact amount needed. With `-v`, a successful parse reports how much
  was used.
- Reads default to 4096 bytes for a stream and 65536 for a datagram
  socket. `--max-buffer` sets the read size. A datagram cut short by a
  small buffer draws a warning that gives the size needed.
- `--max-match-memory` defaults to `64K`.
