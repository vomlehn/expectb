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
   syntax and means the same thing. The one change in behaviour is
   described under [What is consumed](#what-is-consumed).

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
| `a*` | `a` zero or more times |
| `a+` | `a` one or more times |
| `a?` | `a` zero times or once |
| `a{n}` | `a` exactly `n` times |
| `a{n,}` | `a` at least `n` times |
| `a{n,m}` | `a` from `n` to `m` times |
| `a*?`, `a+?`, `a??`, `a{n,m}?`, ... | lazy forms: as few times as will do |

Examples:

```
# STX, then "ok" or an error byte e0 to ef, then two bytes of anything,
# then ETX
expect [02] ( "ok" | [e0:f0] ) .{2} [03];

match {
    # A status reply: anything up to and including the first CR LF
    try [10:f0] .*? [0d 0a] { println "status"; }
    # "ERR" and one or more ASCII digits
    try "ERR" [30-39]+ { println "error"; }
}
```

### Differences from grep

- **A quantifier applies to the whole atom before it.** That atom may
  be a whole hex or text string: `"ab"*` repeats `ab`, and
  `[01 02]{3}` repeats the pair. In grep, `ab*` repeats only `b`. To
  repeat one byte of a string, split the string: `[01] [02]*`.
- **There are no bracket expressions.** `[` already starts a hex
  string. A set of bytes is a range (`[30-39]`), a mask (`[a0:f0]`), or
  an alternation of those (`( [30-39] | [41-46] )`).
- **There are no anchors.** Every pattern is anchored at the start of
  the unconsumed input, as it is today, and `^` and `$` have no use. To
  search for something, put `.*?` in front of it.
- **The lazy quantifiers come from Perl and PCRE, not POSIX.** The
  reason is under [Lazy quantifiers](#why-lazy-quantifiers).
- **There are no back-references.** ERE has none either. They would
  need the matched bytes to be kept, which this design rules out.
- **An empty alternative is a syntax error**, as it is in POSIX: write
  `"a"?`, not `( "a" | )`, and `( )` is an error too. A wholly empty
  pattern, as in `expect;`, is still allowed, as it is today.

### Lexing

The scanner is hand-written, in `expectb-cmd/src/lexer.rs`, and a few
characters need care:

- `{` followed directly by a digit is scanned as one `Repeat(n, m)`
  token, up to and including its `}`. `{` with a space or anything else
  after it is still the brace that opens a block. So in
  `try [01]{2} { ... }` there is no clash for the LALR(1) parser.
- `*?`, `+?`, `??` and `{n,m}?` are each scanned as a single token.
- `.` is the any-byte operator unless a digit follows it. In that case
  it still starts a number, as in `sleep .5`.
- `+` or `-` followed directly by a digit or `.` still starts a number,
  as today. Numbers only follow `sleep`, so `[30-39]+` does nothing
  surprising, but `"a"+5` is a syntax error, not `"a"+ 5`.
- Inside a hex string, `lo-hi` is a new form beside `hh` and `hh:mm`.
  The form `lo-hi:mm` is not allowed.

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

### Matching several patterns

`match` compiles all of its `try` patterns, its horns, into one
program, in the order they are written. Priority between threads only
counts inside a horn: one horn's match never drops another horn's
threads. The command is decided when every horn is decided, or when it
is cut short by the timeout, by the end of the input or by
`--max-retries`. Then:

- The winner is the horn with the longest recorded match. On a tie, the
  first of the tied horns wins. This is the rule `match` uses today.
- If no horn recorded a match, `otherwise` runs if there is one, as
  today.

`expect` is the same with one horn. If that horn records no match,
`expect` fails, as today: with a mismatch error if the horn was
decided, or a timeout error if it was cut short.

### What is consumed

When a command is decided, it consumes every byte that at least one
thread, in any horn, advanced over. That includes the bytes after the
winner's match that some other thread was still trying. The byte that
caused the last thread to fail is not consumed: no pattern matched it,
so the next command sees it.

This is what lets expectb avoid buffering matches. Once every thread
has gone past a byte, nothing will ever need that byte again, so it
can be thrown away straight away.

Here is the one change from today's behaviour. Take the tries `[01]`
and `[01 02 03]`, and the input `01 02 05`:

| Input byte | `[01]` | `[01 02 03]` | Consumed so far |
|---|---|---|---|
| `01` | matches, length 1, decided | still running | `01` |
| `02` | | still running | `01 02` |
| `05` | | fails, decided | `01 02`. `05` is left |

`[01]` wins, and `01 02` is consumed. Today `match` consumes only the
winner's `01` and leaves `02 05` for the next command. A single
`expect` changes too, but only when a repetition went beyond the end of
its match. For example, with `"ab" ( "cd" )?` and the input `abcx`, the
match is `ab` but the `c` is consumed as well.

Neither existing example (`examples/*/`) changes behaviour: each of
their tries is one byte long, and none of them repeats anything.

### Why lazy quantifiers

expectb reads a stream with no end it can see. A command can only
decide when every thread has failed, or when it is cut short. Under the
longest-match rule of POSIX, `.* [0d 0a]` always has a thread still
running, the `.*`, because a later CR LF could make a longer match. So
the command would only ever finish at the timeout. With priorities and
a lazy quantifier, `.*? [0d 0a]` records a match at the first CR LF.
That drops the `.*?` thread, which has lower priority, and the command
is decided at once.

Greedy `.*` keeps its usual meaning. A script that uses it, say to
match "the last CR LF before the timeout", gets that meaning. Because
that is seldom what was wanted, expectb gives a warning when it parses
a pattern that, once it reaches a certain point, can only finish by
being cut short. That is a pattern with a greedy unbounded repetition
whose body can match every byte value, such as `.*`, `[00:00]+` or
`( [00-7f] | [80-ff] ){2,}`. Once such a repetition is entered, its
thread has the highest priority in its horn and never fails, whatever
follows it. The script still runs. A greedy repetition that some byte
can stop, such as `[30-39]*`, gets no warning.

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
  matching needs 840324 bytes, more than --max-match-memory 65536; the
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
| The two thread lists and the closure stack, sized from the largest command | 24 bytes per instruction, plus 4 |
| The record of each horn's match, sized from the largest `match` | 16 bytes per horn |
| The diagnostic tail | 256 bytes |

Each byte of a hex or text string is one instruction, and so is `.`.
`*` and `*?` add two more, and `+` and `?` add one. A horn's end is
one instruction. `{n,m}` costs `m` copies of its body.

**1. `examples/mask-sock`, as it is.** This script has four `expect`
commands and one `match` with two horns, all short masked bytes.

- Programs: 15 instructions, 180 bytes.
- Thread lists: the largest command has 5 instructions, 124 bytes.
- Horn records: 2 horns, 32 bytes.
- Tail: 256 bytes.
- **Total: 592 bytes.**

**2. A text protocol (SMTP-like).** The script has 20 commands like
`expect "220 " .*? [0d 0a];`, at 10 instructions each. It also has 5
`match` commands, each with three horns like `try "250" .*? [0d 0a]`
and `try "4" [30-39]{2} .*? [0d 0a]`, at 27 instructions each.

- Programs: 335 instructions, 4020 bytes.
- Thread lists: the largest command has 27 instructions, 652 bytes.
- Horn records: 3 horns, 48 bytes.
- Tail: 256 bytes.
- **Total: 4976 bytes, about 4.9K.**

**3. Binary 1024-byte frames.** Each frame is matched as
`[1a cf fc 1d] [nn] .{1019}`, which is 1025 instructions. The script has
one `match` that tells 8 frame types apart, and 10 `expect` commands for
single frames.

- Programs: 18450 instructions, 221400 bytes.
- Thread lists: the largest command, the `match`, has 8200
  instructions, 196804 bytes.
- Horn records: 8 horns, 128 bytes.
- Tail: 256 bytes.
- **Total: 418588 bytes, about 409K.**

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

## Looking ahead: XTCE and captures

Describing data structures with XTCE will need *captures*: parts of a
match that are saved under a name, such as a sequence number, to be
printed or sent back later. A capture would be a named group whose
longest possible match is known when the script is parsed, so its
storage can be allocated with everything else. A capture around an
unbounded repetition would be a parse error. The Pike VM would keep,
for each thread, where each capture starts and ends in a ring of
recent bytes. That ring would be sized from the largest capture.

Fixed XTCE fields would compile into byte atoms with masks, and XTCE
restriction criteria into literal or masked bytes, so they fit the
pattern tree above with no change. Fields whose size comes from a
length field earlier in the message don't fit a pure automaton. They
are left for the XTCE study, which will be a separate document written
once this design is settled.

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
  bytes `[05 00]`. A range, such as `100 <= SeqCount <= 300`, does not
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
  masks on each byte it touches. Padding becomes `[00:00]`, or a
  partial mask. *For the matcher:* the masks already cover this.
  Combining several constraints on one byte (`[a0:f0]` and `[05:0f]`
  into `[a5:ff]`) belongs in the compiler.
- **Matching input to a container.** XTCE picks a container through
  inheritance and restriction criteria. That is a decision tree, and it
  compiles naturally into the horns of a `match`, one horn for each
  concrete container. The harder cases aren't regular:
  - a length taken from an earlier field, such as the CCSDS packet
    length;
  - repeat counts given by a dynamic value;
  - entries included only under a condition;
  - strings that end with a terminator or start with a length.

  *For the matcher:* this would need one extension beyond regular
  expressions. A captured value would set a counter, and a counted
  repetition would read it. The bound on the counter comes from the
  size of its field (a 16-bit length means at most 65536). So the
  streaming matcher can skip that many bytes without buffering them,
  and only captured bytes need storage. The matcher should leave room
  for counters of that kind, even though it won't have them at first.
- **Raw and engineering values.** Calibrators convert raw values into
  engineering units. Constraints written in engineering units would
  have to be inverted to give raw bytes, which is only simple for
  linear calibrators. The proposal is to match on raw values, and
  leave engineering units to printing.

## Settled in review

- Error messages print a tail of the last 256 bytes looked at.
- An empty alternative is a syntax error.
- A pattern that can only finish by being cut short draws a warning
  when the script is parsed.
- How matching works is described in a MATCHING section of expectb(1).
- The matcher's memory is capped by `--max-match-memory`, given when the
  parse starts. If the cap is too small, the parse error gives the
  exact amount needed. With `-v`, a successful parse reports how much
  was used.
- Reads default to 4096 bytes for a stream and 65536 for a datagram
  socket. `--max-buffer` sets the read size. A datagram cut short by a
  small buffer draws a warning that gives the size needed.
- `--max-match-memory` defaults to `64K`.
