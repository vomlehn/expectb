# Parity with expect(1)

Status: an audit of expectb against expect(1) 5.45.4, made in November
2026 to choose what to do next, and closed on 2026-12-06: every
expect(1) feature is now in expectb, partly in it, or a deliberate
difference.

The marks are: **Yes**, expectb has it; **Partly**, it has some of it;
**No**, it hasn't; **Different**, it differs on purpose.

## Commands

| expect(1) | expectb | Mark |
|---|---|---|
| `expect` with patterns and bodies | `expect` and `match { try ... }` | Yes |
| `-timeout` | `within` | Yes |
| `-notransfer` | `peek` | Yes |
| `-nocase` | `config anycase`, and `anycase` on one `expect` or `match`, in both directions | Yes |
| `-re`, `-gl`, `-ex` | one pattern language, grep-like, over bytes | Different |
| `-indices`, `$expect_out(0,string)` | captures, `try($x)`, `$x = expect ...` | Yes |
| `$expect_out(1,string)` and other groups | none: structure comes from XTCE | Different |
| `$expect_out(buffer)` | `received()` | Yes |
| `timeout`, `eof`, `default` | `timeout`, `eof`, `otherwise` | Yes |
| `full_buffer` | `overrun`, a clause and a kind of value, as `timeout` and `eof` are | Yes, and on always |
| `null` pattern, `remove_nulls` | bytes are kept, and `0x[00]` matches a NUL | Different |
| `exp_continue`, `-continue_timer` | `expect continue`, `config continue_timer` | Yes |
| `expect_before`, `expect_after` | the same | Yes |
| `expect_background` | none: one I/O object, read by the command that waits on it | Different |
| `expect_user` | `expect_tty`, which reads a line, not patterns | Partly |
| `expect_tty` | `expect_tty`, `expect_tty_secret`, reading a line | Partly |
| `send` | `send`, over bytes | Yes |
| `send -s`, `send_slow` | `send slow`, with `config slow = { Bytes = ...; Seconds = ...; };` | Yes |
| `send -h`, `send_human` | `send human`, with `config human = { Average = ...; ... };` | Yes |
| `send -break` | `control io tty break;` | Yes |
| `send -null` | `send 0x[00];` | Yes |
| `send -i` | one I/O object | Different |
| `send_user`, `send_error` | `print`, `eprint` and their `ln` forms | Yes |
| `send_tty` | `send_tty` | Yes |
| `send_log` | `send_log` | Yes |
| `log_user` | `config log_user` | Yes |
| `log_file file` | `config log_file`, logging what `log_user` shows | Yes |
| `log_file -noappend`, `-a` | `config log_append = false`, `config log_all` | Yes |
| `log_file -info` | `$f = config log_file;` | Yes |
| `log_file -open`, `-leaveopen` | none: the log is a file `config log_file` names | Different |
| `match_max` | `config match_max`, `--match-max`, and `max` on one `expect` | Yes |
| `timeout` | `config timeout`, `-t` | Yes |
| `interact` | `interact`, anywhere, with `input` and `output` clauses, `timeout` and `eof`, left with `break`; `--interact` after the script | Yes |
| `spawn program` | started before the run: the `pipe` I/O type, with no terminal, or a terminal through `run-on-pty` | Different |
| `spawn -open` | the `fd` I/O type | Yes |
| `spawn_id`, `-i`, `any_spawn_id`, `user_spawn_id` | one I/O object for a run; a program runs several scripts on threads | Different |
| `close` | at the end of the run | Partly |
| `wait`, `exp_pid` | none: the program is started outside the script | Different |
| `exit status` | `exit success`, `exit failure`, `exit n` | Yes |
| `exit -onexit` | `on_exit { ... }` | Yes |
| `exit -noexit` | none: `exit` ends the run | Different |
| `sleep` | `sleep` | Yes |
| `timestamp` | `timestamp()` | Yes |
| `stty` | the `tty` I/O type's settings, and `control io` | Partly |
| `parity` | a mask in a pattern, as `0x[41:7f]`; the `tty` I/O type's parity setting | Different |
| `trap` | none: a signal ends the run | Different |
| `debug`, `exp_internal`, `strace` | `-d` and `-v`, for the whole run | Partly |
| `exp_version` | `-V` | Partly |
| `system`, `exec` | functions a program gives, with `call` | Partly |
| `fork`, `disconnect`, `overlay` | | Different |
| `interpreter` | | Different |

Table: expect(1)'s commands in expectb

## The command line

| expect(1) | expectb | Mark |
|---|---|---|
| `-c cmds` | `-c` | Yes |
| `-f file`, `-` for standard input | `-f`, and the first argument | Yes |
| `-d` | `-d` | Yes |
| `-D` (the debugger) | | Different |
| `-i` (interactive) | | Different |
| `-b` (read a line at a time) | | Different |
| `-n`, `-N` (skip the rc files) | no rc files are read; expectb's `-n` is "check, don't run" | Different, and kept |
| `-v` (version) | `-V`; expectb's `-v` is verbose | Different, and kept |
| `--` | `--` | Yes |
| the script's arguments, `argv` | the I/O object's arguments; values come from `--var` | Different |

Table: expect(1)'s command line in expectb

## The language

expect(1) is Tcl, with all of Tcl's language. expectb's is its own.

| Tcl | expectb | Mark |
|---|---|---|
| `set`, `expr`, `incr` | assignment, typed expressions, `+=` and kin | Yes |
| `if`, `else` | the same | Yes |
| `while`, `for`, `foreach` | `loop` with `if` and `break` | Partly |
| `proc` | `fn`, called with `call`, and `return`; recursion only with `--recursion=allow` | Yes |
| string commands: `string length`, `format`, `scan` | slices, `as`, `text()` | Partly |
| `regexp`, `regsub` on a value | patterns match only input; values are compared | Different |
| `open`, `puts`, `gets`, files | only the log, `config log_file`; a program adds others as functions | Different |
| `env(NAME)` | `env "NAME"` | Yes |
| `catch`, `error` | `match` clauses for `timeout`, `eof` and `otherwise`; any other error ends the run | Different |
| `source` | none: a script is one file or `-c` text | Different |
| lists, arrays, dicts | arrays of numbers; XTCE containers | Partly |
| global variables, `timeout` among them | settings in `config`, apart from variables | Different |

Table: Tcl's language in expectb

## Deliberate differences

These are expectb's design, not gaps, and are listed so that they aren't
taken for ones.

- **Bytes, not text.** NUL bytes are kept and matched like any other, so
  there is no `remove_nulls` or `null` pattern.
- **One pattern language,** grep-like over bytes, in place of `-gl`,
  `-re` and `-ex`; a glob or exact pattern is written in it.
- **No capture groups.** A capture is the whole match. Structure inside
  a message comes from XTCE.
- **Settings in `config`,** out of the variable name space; see
  [design.md](design.html).
- **Memory fixed before the run,** so `match_max` is a limit known when
  the script is parsed. See [allocation.md](allocation.html).
- **The program is started before the run,** not by `spawn`. The `pipe`
  I/O type starts one with no terminal; `run-on-pty program -- expectb
  ... fd 3` starts one on a pseudo-terminal, as its controlling
  terminal, for programs that read passwords from `/dev/tty`, buffer by
  line or use job control. What this gives up: choosing the program as
  the script runs, starting another after one ends, and the program's
  process ID and exit status in the script, so `wait` and `exp_pid`
  have nothing to report. A tester talks to one peer for a run, so these
  rarely matter; the exit status, the one a test is likeliest to want,
  could be had outside the script, from `run-on-pty`.
- **Errors end the run,** with no `catch` or `error`. What a test most
  often must survive, a peer that doesn't answer, or answers wrongly or
  closes, `match`'s `timeout`, `otherwise` and `eof` clauses handle; a
  failed `send`, I/O error or function is a failed test, which the exit
  status and the log report.
- **Patterns match only input,** so there is no `regexp` or `regsub` on
  values. A value that came is compared, and XTCE decodes a message's
  fields into typed values, rather than a pattern picking them out.
- **No files** but the log. A test takes its inputs from `--var` and
  XTCE, and leaves its results in the log and its exit status; a
  program that embeds libexpectb can give a script others, as functions
  it calls with `call`.
- **No `trap`.** Signals belong to the whole process, and libexpectb is a
  library that several threads may run scripts in at once, so no script
  can own one. A signal ends the run, as it ends any program that
  doesn't catch it.
- **One I/O object for a run,** so there is no `spawn_id`, `-i`,
  `any_spawn_id`, `send -i` or `expect_background`. Several peers at once
  are several scripts, each on its own thread, in a program that embeds
  libexpectb and lets them signal one another through its functions, as
  [the FTP example](../test/ftp) does. Giving one script several I/O
  objects would change the matcher, the memory sizing and every command
  that reads or writes.
- **No Tcl tooling:** `fork`, `disconnect`, `overlay`, `interpreter`,
  `source`, the debugger, `-D`, and the interactive and line-at-a-time
  modes, `-i` and `-b`, belong to a Tcl tool more than to a protocol
  tester. `exit -noexit` and `log_file -open` and `-leaveopen` have no
  use where `exit` ends the run and the log is a file.
- **No `parity` command.** A pattern ignores the top bit with a mask, as
  `0x[41:7f]`, and the `tty` I/O type sets the line's parity, as
  `7e1`; what `received()` and the log show is what came.

## Where the line is drawn

As of 2026-12-06, expectb matches expect(1) where a protocol tester
needs it, and differs on purpose elsewhere, as above; nothing is left
marked **No**. What was added since the audit: `send slow` and `send
human`; `config anycase`; `config match_max`, `config log_append`,
`config log_all`, `send_log` and `on_exit`; `overrun`, for
`full_buffer`; procedures, `fn` and `return`; and `interact` inside a
script.
