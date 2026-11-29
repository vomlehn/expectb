# Parity with expect(1)

Status: an audit of expectb against expect(1) 5.45.4, as of November
2026, for choosing what to do next. Matching expect(1) is expectb's
first goal, so each gap here is a candidate, unless it is listed as a
deliberate difference.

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
| `null` pattern, `remove_nulls` | bytes are kept, and `hex [00]` matches a NUL | Different |
| `exp_continue`, `-continue_timer` | `expect continue`, `config continue_timer` | Yes |
| `expect_before`, `expect_after` | the same | Yes |
| `expect_background` | | No |
| `expect_user` | `expect_tty`, which reads a line, not patterns | Partly |
| `expect_tty` | `expect_tty`, `expect_tty_secret`, reading a line | Partly |
| `send` | `send`, over bytes | Yes |
| `send -s`, `send_slow` | `send slow`, with `config slow = { Bytes = ...; Seconds = ...; };` | Yes |
| `send -h`, `send_human` | `send human`, with `config human = { Average = ...; ... };` | Yes |
| `send -break` | `control io tty break;` | Yes |
| `send -null` | `send hex [00];` | Yes |
| `send -i` | one I/O object | No |
| `send_user`, `send_error` | `print`, `eprint` and their `ln` forms | Yes |
| `send_tty` | `send_tty` | Yes |
| `send_log` | `send_log` | Yes |
| `log_user` | `config log_user` | Yes |
| `log_file file` | `config log_file`, logging what `log_user` shows | Yes |
| `log_file -noappend`, `-a` | `config log_append = false`, `config log_all` | Yes |
| `log_file -info` | `$f = config log_file;` | Yes |
| `log_file -open`, `-leaveopen` | | No |
| `match_max` | `config match_max`, `--match-max`, and `max` on one `expect` | Yes |
| `timeout` | `config timeout`, `-t` | Yes |
| `interact` | `interact`, anywhere, with `input` and `output` clauses, `timeout` and `eof`, left with `break`; `--interact` after the script | Yes |
| `spawn program` | started before the run: the `pipe` I/O type, with no terminal, or a terminal through `run-on-pty` | Different |
| `spawn -open` | the `fd` I/O type | Yes |
| `spawn_id`, `-i`, `any_spawn_id`, `user_spawn_id` | one I/O object for a run | No |
| `close` | at the end of the run | Partly |
| `wait`, `exp_pid` | none: the program is started outside the script | Different |
| `exit status` | `exit success`, `exit failure`, `exit n` | Yes |
| `exit -onexit` | `on_exit { ... }` | Yes |
| `exit -noexit` | | No |
| `sleep` | `sleep` | Yes |
| `timestamp` | `timestamp()` | Yes |
| `stty` | the `tty` I/O type's settings, and `control io` | Partly |
| `parity` | a mask in a pattern, as `hex [41:7f]`; the `tty` I/O type's parity setting | Different |
| `trap` | none: a signal ends the run | Different |
| `debug`, `exp_internal`, `strace` | `-d` and `-v`, for the whole run | Partly |
| `exp_version` | `-V` | Partly |
| `system`, `exec` | functions a program gives, with `call` | Partly |
| `fork`, `disconnect`, `overlay` | | No |
| `interpreter` | | No |

## The command line

| expect(1) | expectb | Mark |
|---|---|---|
| `-c cmds` | `-c` | Yes |
| `-f file`, `-` for standard input | `-f`, and the first argument | Yes |
| `-d` | `-d` | Yes |
| `-D` (the debugger) | | No |
| `-i` (interactive) | | No |
| `-b` (read a line at a time) | | No |
| `-n`, `-N` (skip the rc files) | no rc files are read; expectb's `-n` is "check, don't run" | Different, and kept |
| `-v` (version) | `-V`; expectb's `-v` is verbose | Different, and kept |
| `--` | | No |
| the script's arguments, `argv` | the I/O object's arguments; values come from `--var` | Different |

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
| `source` | | No |
| lists, arrays, dicts | arrays of numbers; XTCE containers | Partly |
| global variables, `timeout` among them | settings in `config`, apart from variables | Different |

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
  [design.md](design.md).
- **Memory fixed before the run,** so `match_max` is a limit known when
  the script is parsed. See [allocation.md](allocation.md).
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
- **No `parity` command.** A pattern ignores the top bit with a mask, as
  `hex [41:7f]`, and the `tty` I/O type sets the line's parity, as
  `7e1`; what `received()` and the log show is what came.

## What could come next

In the order recommended, with a rough size.

Done since the audit: `send slow` and `send human`, with `config slow`
and `config human` set as XTCE aggregates are, their types defined in
libexpectb's `xtce/expectb.xtce`; and `config anycase`, which was
`config nocase`, and `anycase` on one command. expectb's command-line
letters stay as they are, though `-v` and `-n` mean other things in
expect(1). Then the small settings: `config match_max`, set in a script;
`config log_append` and `config log_all`, for `log_file`'s `-noappend`
and `-a`, with the log now following `log_user` as expect(1)'s does;
`send_log`; and `on_exit { ... }`, for `exit -onexit`. Then `overrun`,
for `full_buffer`: a byte that would make what came more than a
command's `max`, with nothing matched, cuts it short, as `timeout` and
`eof` do, in `expect` and `match` alike, with an `overrun` clause in
`match`, `expect_before` and `expect_after`. Unlike expect(1), which
drops the oldest bytes and goes on when there is no `full_buffer`, it is
always on: `max unbounded` scans without limit. Then procedures in
scripts, `fn` and `return`, with recursion an error unless
`--recursion` allows it; see [procedures.md](procedures.md). Then
`interact` inside a script, with clauses on what the person types and
what the I/O object sends, left with `break`; see
[interact.md](interact.md). `spawn` is no longer a candidate: starting
the program before the run, with `pipe` or `run-on-pty`, covers it, as
[Deliberate differences](#deliberate-differences) says. Nor are
`trap`, `parity`, `catch`, files and `regexp` on values, which were
judged not worth having in a protocol tester, for the reasons given
there.

1. **Several I/O objects in one run,** with `-i`, `spawn_id` and
   `any_spawn_id`, and `expect_background`. Large: the matcher, the
   memory sizing and every command that reads or writes change. Waits
   for a test that needs two peers at once, rather than two runs.
2. **Probably out of scope:** `fork`, `disconnect`, `overlay`,
   `interpreter` and the debugger, `-D`, which belong to a Tcl tool
   more than to a protocol tester.
