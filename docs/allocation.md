# Design: no memory allocation while a script runs

Status: implemented, as expectb(1) and libexpectb(3) describe. This
document gives the design and the reasons for it; the differences from
the proposal reviewed are noted under [Settled in review](#settled-in-review).

This is a way to say that expectb must not allocate memory while a
script runs, how expectb keeps to it, and how it reports the memory it
uses.

## Goals

1. Let the person running expectb say that memory may only be allocated
   while the script is being parsed and made ready, and none once it
   starts running: `--mem-alloc=parsing-only`.
2. In libexpectb, have every buffer a script needs allocated by the time
   `Expectb::new` returns. Where that can't be done, `Expectb::new`
   returns an error saying what would still allocate, before any command
   runs.
3. Check the run, and fail the command that allocates, with an error
   naming its line, when an allocation happens anyway, from a bug in
   expectb or in an I/O object.
4. Report how much memory was allocated, with `-v` at the end of a run,
   and anywhere in a script with a new command.
5. Keep simple things simple: without the option, expectb behaves as it
   did before, and a script needs no change to run under it, as long as
   it uses only the commands that run without allocating.

Being free of allocation while running matters for tests that must not
pause unpredictably, for testing on systems where the allocator is slow
or shared, and as a step towards running where there is no allocator at
all.

## The option

```
--mem-alloc=parsing-only   memory may be allocated until the script starts
                           running, and not after (the default)
--mem-alloc=any            memory may be allocated at any time
```

**What "parsing" covers.** Here, parsing means everything before the
first command runs, not only reading the script. An expectb run goes
through these steps:

| Phase | Allocates under `parsing-only`? |
|---|---|
| Reading the command line | yes |
| Parsing and compiling the script, within `--max-match-memory` | yes |
| Opening the I/O object, including DNS lookups | yes |
| `Expectb::new`: the input buffer, the matcher, standard input and output's buffers | yes, and this is the last |
| Running the script, from its first command to its last | **no** |
| Reporting the result: the final error message, the `-v` report | yes; see [Errors](#errors) |

Table: What each phase allocates under parsing-only

With `-n`, the commands are checked without running them; the I/O
object isn't made, so it isn't checked.

**Room for later values.** A later policy could forbid more, for example
allocation while the I/O object is opened, which would need DNS lookups
done while the script is read. None is proposed now.

## What runs without allocating

The matching design, in `matching.md`, already fixed the largest part,
the matcher's memory and the input buffer, at parse time. What the run
used to allocate besides, and what was done about it:

| Where | Change |
|---|---|
| `Expectb::execute` copied the command list, to borrow it while running | the list is kept in an `Rc`, which is cloned |
| `send` joined its pieces into a `Vec` | bytes written in the script are joined when it is parsed; a single name's bytes are written where they are |
| `print` and the others joined their text | text written in the script is written a piece at a time |
| `if` copied both sides to compare them | single pieces are compared where they are |
| `match` collected its tries, and their patterns, into `Vec`s | without `expect_before` and `expect_after`, its own tries are used as they are, and the patterns only gathered for a program compiled while running |
| standard output's and input's buffers are made the first time they are used | they are used in `Expectb::new` |
| An assignment, or a capture, made a new `Vec` for each value | each name has a buffer, made before the run from the longest value the name can hold, which the parser knows; a value is copied into it, and the name keeps it while it holds a number or `none` |
| A value of several pieces, and a joined `send`, were built in a new `Vec` | they are joined in a scratch buffer, made before the run for the longest of them |
| What `expect` and `match` captured was moved out of the capture buffer | it is copied from it into the name, so the buffer, made for the longest capture, is kept |
| `config` gave a setting after describing the I/O object, which copies its addresses | the I/O object is described once, before the run, and text settings are copied into the name's buffer, sized for the longest host name, login name or path |
| A pattern that uses names was filled in and compiled into a new program | it is compiled into a program made before the run, for the most instructions its names' values can compile into |
| `expect_before` and `expect_after` were cloned when they ran, and their tries collected with the command's | what they add is shared through an `Rc`, and the tries are indexed where they are; the joint program is compiled into the same room |
| `peek` grew the input buffer to give back what it matched | the buffer has room past a read for the longest a `peek` gives back |
| `print` of values formatted and joined them | each piece is written as it is, to standard output and the log file |
| `if` with values of several pieces joined both sides | they are compared a slice at a time |
| `call` built its arguments, the context and its result in new `Vec`s | arguments are borrowed, or joined in room made for each; the result goes in room made for the longest; the table of functions is lent while it runs |
| `send_tty`, `expect_tty` and `expect_tty_secret` built their text, and the line read | the prompt is written a piece at a time, and the line read into the scratch buffer; opening `/dev/tty` allocates nothing |
| `pattern` copied the pattern | the name shares it through an `Rc` |
| `config log_file` copied its path | the path is shared through an `Rc`, and opening the file allocates nothing |
| The `-v` and `-d` traces format each command | not counted: the trace is expectb's output, not the script's |

Table: What used to allocate, and what was done

Every command runs without allocating, as expectb(1) says, as long as
each value it stores or keeps has a longest length: so every I/O object
does, `file`, `fifo`, `pipe`, `fd`, `stdio`, `tty` and `socket`, and
every command but these, which a script using them is refused for under
`parsing-only`:

| What | Why |
|---|---|
| anything with `max unbounded`, and a value joined from one | it keeps all that came, with no limit |
| anything that relies on `--match-max` or `--expect-tty-max` when it is unbounded | its longest length then has no limit |
| `peek` of a pattern with no longest match | it must keep all it matched, to give it back |
| a call of a function with no longest result | its result has no limit; the built-in ones all have one |

Table: What allocates under parsing-only, and why

A function a program adds must not allocate itself; the run's check
catches one that does.

### Sizes known only when the script runs

What a name can hold is worked out when the script is parsed, but two
limits are only given to `Expectb::new`: `RunOptions::match_max`, the
most an `expect` or `match` keeps of what came when its pattern has no
longest match (2000 by default, as expect(1)'s `match_max`), and
`RunOptions::expect_tty_max`, the longest line `expect_tty` takes. So a
size is recorded as a number of bytes plus a number of each limit, as
`3 + 1 × match_max` for `$y = "id " $l` where `$l` keeps up to the
default. Adding, taking the larger, and repeating work on each part, so
a size is never smaller than what it bounds. `Expectb::new` works out
each one once it has the limits, and refuses, under `parsing-only`, a
script that relies on a limit given as none, naming the line that does.

A script may change `match_max` as it runs, with `config match_max`.
Since every setting's value is a constant, written in the script, the
sizes are worked out for the largest: the one the run starts with or
any `config match_max` sets, wherever it is, or none if any of them is
none.

### What `expect` and `match` keep

An `expect` or `match` keeps what came only when something uses it: it
is assigned to a name, a `try` captures, or a `timeout`, `eof`,
`overrun` or `otherwise` clause names it, as `eof($e) { ... }` does, or
an `expect_before` or `expect_after` clause does. It keeps at most its
`max n`, or the default: a byte that would make what came more than
that, with nothing matched, cuts the command short by an overrun, and
is left for the next command, so what it keeps never grows past its
limit. An `expect_before` or `expect_after` clause's name keeps to the
default whatever the command's own limit; beyond it, it drops the
oldest bytes, a block at a time, so the capture buffer needs room for
twice the most it keeps, and the name is marked truncated, which
`call truncated($x)` gives.

There is no `received()` without an argument, no record of what the
last command took in: a script that wants it names it, so nothing is
shared between commands, and a command that keeps nothing costs
nothing.

The buffers are only made under `parsing-only`. Under `any`, a name's
buffer grows as values need, as before, so a script with a long longest
value doesn't take its memory unless it is asked to.

Only allocations by Rust code are seen. Memory the C library allocates
for itself, as `getaddrinfo` does, isn't, but the C calls made while
running (`recv`, `send`, `poll`, `setsockopt`) don't allocate.

## Commands carry their line

Every command records where it is in the script, so that errors and
reports can say "the send at line 12", as the `--max-match-memory` error
already does.

- `Cmds::push_at` takes the command's line along with the command. The
  parser has it, from the token that starts the command. `Cmds::push`
  gives a line of 0, for a program that builds commands itself.
- What the command is, such as `send` or `assignment to $x`, is worked
  out from its text when it is added, so that naming it later allocates
  nothing.

## The library interface

**How to run.** `Expectb::new(io, cmds, &RunOptions)` takes the settings
of expectb's command line options in a `RunOptions`, whose `Default` is
expectb's, and returns a `Result`. Its fields are the read size, the
most reads, the timeout, the trace, `log_user`, the most an `expect`
or `match` keeps (`match_max`), the longest line `expect_tty` takes
(`expect_tty_max`), the allocation policy and whether the run is
checked. The memory limit the script was compiled with comes with its
commands.

**The policy** is `RunOptions::mem_alloc`:

```rust
/// When libexpectb may allocate memory.
pub enum MemAlloc {
    /// At any time
    Any,
    /// Only until the script starts running: everything a run needs is
    /// allocated before its first command
    ParsingOnly,
}
```

**What can't promise.** Commands and I/O objects can be supplied from
outside libexpectb, and the library can't know whether those allocate.
So the `Cmd` and `Io` traits each have a method saying so:

```rust
/// Whether this runs without allocating memory, once made.
fn runs_without_allocating(&self) -> bool {
    false
}
```

The default is `false`, so a command or I/O object nobody has checked is
refused under `ParsingOnly` rather than trusted. A command answers for
itself alone; `Cmd::blocks` gives the blocks of commands inside it, such
as a `loop`'s or a `match`'s clauses, which answer for themselves.

**The error from `Expectb::new`.** Under `ParsingOnly`, it asks the I/O
object and every command, and fails with all those that answer `false`:

```
expectb: --mem-alloc=parsing-only can't be kept: these would allocate
while the script runs: the assignment to $x at line 3; the call at line 7
```

**Checking is for the run, not for `new`.** `Expectb::new` itself never
checks allocation: it is the last step of making the script ready, and
allocating is what it is there for. Whether the run is checked is
decided by `RunOptions::check_allocation`:

| `check_allocation` | Under `ParsingOnly`, the run is |
|---|---|
| `true`, the default | checked: every command's allocations are counted, and one that allocates fails |
| `false` | not checked: kept free of allocation by design, as promised by `runs_without_allocating`, but nothing is counted |

Table: What check_allocation does under ParsingOnly

Either way, what can't promise is refused. `false` is for programs that
use libexpectb without installing its allocator, described next, as the
C, C++ and Python interfaces do. Under `Any` there is nothing to check.

**The other languages.** C and C++ give the policy in `eb_options`'s
`mem_alloc`, `EB_MEM_ALLOC_ANY` or `EB_MEM_ALLOC_PARSING_ONLY`, and
Python as `run(mem_alloc="any")` or `"parsing-only"`. Their runs aren't
checked.

## Checking the run

`runs_without_allocating` is a promise, and promises can be broken by a
bug, or by a change inside Rust's standard library. So a run made by
`Expectb::new` under `ParsingOnly` is also checked.

**The counting allocator.** libexpectb provides a global allocator,
`libexpectb::alloc::Counting`, which passes every request to the system
allocator and counts what it does. expectb installs it:

```rust
#[global_allocator]
static ALLOCATOR: libexpectb::alloc::Counting = libexpectb::alloc::Counting;
```

- **What it counts:** the allocations and frees made, their bytes, the
  bytes in use, and the most ever in use. These serve the check and the
  [reports](#reporting-memory).
- **Only the running thread is counted.** The counts are thread-local,
  with constant initialisers and no destructor, so keeping them doesn't
  allocate either. expectb runs a script on one thread. Other threads,
  such as the test harness's, aren't counted.
- **The cost** is a few thread-local additions for each allocation and
  free.
- **Knowing it is installed.** The allocator sets a flag the first time
  it is used, which in any real program is long before a script runs.
  `execute` reads the flag, so finding out allocates nothing.

**If the allocator isn't installed,** a checked run can't be checked, so
`execute` fails before the first command, and says what to do:

```
expectb: the run can't be checked: install libexpectb::alloc::Counting
as the global allocator, or set RunOptions::check_allocation false
```

**Checked after every command.** `Cmds::execute` reads the count of
allocations after each command. If it has gone up, the run stops with an
error naming the command and its line. A command inside a `loop` or a
`match` is named, not the `loop` or `match` around it:

```
expectb: under --mem-alloc=parsing-only, the send at line 12 allocated
48 bytes in 2 allocations while the script ran
```

The count is read after the `-v` or `-d` trace of the command is
written, so the trace isn't counted against it.

The allocation itself does happen: an allocator can't fail one without
Rust aborting the process. What a checked run guarantees is that an
allocation never goes unnoticed, and that the script stops at the
command that made it.

**expectb always checks.** It installs the allocator, so it makes its
`Expectb` with `new`, and has no option to turn the check off.

## Reporting memory

The counting allocator keeps counts under either policy, so memory can be
reported whether or not allocation is limited.

**With `-v`,** expectb reports at the end of the run, whether the script
succeeds or fails:

```
expectb: memory: 177647 bytes in 1061 allocations before the run, none
while it ran; 43534 bytes in use, at most 54760
```

Under `any`, the "while it ran" figure is whatever was allocated, for
example "1043 bytes in 6 allocations while it ran". This goes with the
`--max-match-memory` report that `-v` gives after the parse.

**Anywhere in a script,** the `memory` command reports the same counts,
at the point where it runs:

```
memory;
```

It writes one line on stderr, naming its own line, and reports the
counts so far:

```
expectb: memory at line 12: 177647 bytes in 1061 allocations before the
run, none since; 43534 bytes in use, at most 54760
```

- It takes no arguments, so it is as simple to use as `break`.
- It allocates nothing, so it can be used under `parsing-only`.
- Put inside a `loop`, it shows whether memory use grows from one
  iteration to the next.
- Without the counting allocator, as in a program that doesn't check
  the run, it says that memory isn't being counted.

## Errors

A run can end with an error, and its message is formatted after the
command fails. A command that fails isn't checked: its error, such as an
`expect` that timed out, holds the pattern as text and the bytes looked
at, and building it allocates. Since the run stops there, that
allocation can't upset a later command. The error and the `-v` report
are written to stderr, which isn't buffered.

Making the error path allocation-free too, by holding the pattern by
`Rc` and the tail of the input in a fixed array, was proposed and left
for later.

A panic allocates its message. A panic during the run is a bug in
expectb, and ends the run anyway, so it isn't checked.

### Errors a run goes on after

Some errors are a normal outcome that the script handles and goes on
from: a packet that matches an XTCE container's pattern but doesn't
decode, such as one whose CRC is wrong, is `nomatch`. The rule for all
operational software is that allocating after setup needs a designation
made at parse time or at initialization, except while handling an
error, where avoiding allocation is highly preferred but not required.
So:

- **expectb's own error paths allocate nothing,** where a run goes on
  after them. An `Xtce`'s run-time methods fail with an `XtceError`,
  whose text, naming the field, is held in place, up to
  `XTCE_ERROR_MAX` bytes.
- **What a codec allocates for its own error is allowed.**
  `alloc::handling_error()` runs a call, and if the call fails, moves
  what it allocated out of the counts the run is checked against and
  into `error_allocations` and `error_bytes`. A call that succeeds and
  allocates is still refused, so a codec that starts allocating on
  its success path is still caught. libexpectb's XTCE codec wraps each decode
  in it.
- **`-v` reports it apart:** "... while it ran, and 3 bytes in 1
  allocation handling errors; ...".
- **tcsxtce-parse allocates nothing either:** a failed decode's error
  holds the field's number, not a copy of its name, and
  `codec_error()` in libexpectb's XTCE codec looks the name up in the mission,
  borrowed, when it makes the `XtceError`, so the field is still named
  and a bad packet allocates nothing at all. `handling_error()` stays,
  so that a codec that does allocate for its errors is still allowed
  to.

## Looking ahead: XTCE and captures

This fits the decisions already made for captures and for XTCE:

- A captured match is kept whole, and its storage is sized at parse
  time, from the pattern's maximum length, and made by `Expectb::new`,
  as each name's is. `peek` could be made to work the same way, with an
  input buffer made for the longest match it gives back.
- XTCE sizes that come from other fields, such as length fields, need a
  maximum known at parse time for the same reason. A size with no
  maximum makes `runs_without_allocating` answer `false` for that
  command, so the script still runs under `any`, and is refused, with
  the reason and the line, under `parsing-only`.
- `memory;` is a plain keyword, and names keep their `$` sigil, so it
  doesn't take a name XTCE might want.

## Implementation

| File | What it has |
|---|---|
| `libexpectb/src/alloc.rs` | `MemAlloc`; the `Counting` allocator, its thread-local counts and its installed flag; reading the counts and writing a report |
| `libexpectb/src/lib.rs` | `RunOptions`; `Expectb::new`, which takes it and returns a `Result`, and makes each name's buffer and the scratch and capture buffers; storing values in those buffers; `execute`, which keeps the commands in an `Rc` and fails a checked run without the allocator; the check after each command; the memory report; the new error variants |
| `libexpectb/src/cmd.rs` | `Cmd::runs_without_allocating` and `Cmd::blocks`; each command's line and what it is, kept by `Cmds`; `Cmds::execute` checking each command; the `Memory` command; the paths of `send`, `print`, `if` and `match` that don't allocate |
| `libexpectb/src/value.rs` | comparing single pieces; a value's bytes when it is written in the script; storing a value in a name's buffer, and joining its pieces |
| `libexpectb/src/resolve.rs` | the longest value of each name, and of each joined `send`, for the buffers |
| `libexpectb/src/io.rs`, `socket.rs`, `fdio.rs` | `Io::runs_without_allocating`, `true` for every I/O object |
| `libexpectb/src/lexer.rs`, `parser.lalrpop` | the `memory` keyword and command; each command's line passed to `Cmds::push_at` |
| `libexpectb/capi`, `libexpectb/python` | `mem_alloc` in `eb_options` and in `run()` |
| `expectb-cmd/src/main.rs` | `--mem-alloc`, the global allocator, the `-n` check, and the `-v` report |
| Tests | a command that promises not to allocate and does, caught with its line; refusal by `new`, by `-n` and in C and Python; a checked run on a file; `memory;` |

Table: The files that implement it

## Settled in review

- The option is `--mem-alloc`, with the values `any` and
  `parsing-only`. "Parsing" means everything before the first command
  runs.
- An allocation while a checked run is running fails the command that
  made it, with an error; the process isn't aborted.
- `Expectb::new` takes the policy, with the other settings of a run, in
  `RunOptions`, and returns a `Result`. It doesn't check allocation
  itself. A run is checked unless `check_allocation` is false.
- Every command carries its line in the script. A column, which the
  proposal had in a `Location`, isn't kept.
- `-v` reports the memory allocated, and the `memory` command reports it
  anywhere in a script.
- The default was `any` at first, so that a script that used what still
  allocated ran without a change. It became `parsing-only` in November
  2026, under the rule that the more restrictive choice is the default:
  a script that needs memory while it runs is refused, with the line of
  each command that does and the advice to give it a limit or run with
  `--mem-alloc=any`, where a permissive default would never say that a
  script needs memory it can't know before it runs. expectb is meant for
  places where memory is short, which expect(1) isn't. With it,
  `--expect-tty-max` defaults to 2000 bytes, expect(1)'s `match_max`,
  which limits its `expect_user` too, rather than to no limit.
- The command is `memory;`.
- expectb has no option to run unchecked; `check_allocation` is for
  programs without the counting allocator.
- The traces of `-v` and `-d`, and the error of a command that fails,
  aren't counted.
