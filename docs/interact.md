# Design: `interact` inside a script

Status: implemented, as expectb(1) describes. The decisions made in
review are under [Settled in review](#settled-in-review), and the ways
the implementation differs from this design under
[How it was built](#how-it-was-built).

expect(1)'s `interact` hands the program to the person at the terminal,
anywhere in a script. While it runs, patterns on what the person types,
and on what the program sends, run bodies of commands, and a body can
`return` to the script, which goes on after the `interact`. expectb has
only `--interact`, which hands the I/O object over once the script has
ended, with no patterns. This was item 1 of the list of what could come
next in [parity.md](parity.html#where-the-line-is-drawn).

## Goals

1. **Parity with expect(1)'s `interact`,** as scripts use it: an escape
   sequence the person types to run commands or to leave, patterns on
   the program's output, and `eof` and `timeout`.
2. **Simple things simple:** `interact;` alone does what `--interact`
   does now, at that point in the script, and the script goes on after
   it.
3. **Read like `match`,** the command it resembles: the same clauses,
   names in parentheses and pattern language, so nothing new needs
   learning but which side a pattern watches.
4. **Memory fixed before the run,** as [allocation.md](allocation.html)
   needs, so `interact` runs under the default
   `--mem-alloc=parsing-only`.

## What expect(1) has

| expect(1) | This design |
|---|---|
| `interact` with no arguments | `interact;` |
| patterns on what the user types, the default | `input($k) pattern { ... }` |
| `-o`, patterns on what the program sends | `output($s) pattern { ... }` |
| `return` in a body, which leaves `interact` | `break;`, as a `loop` is left; see below |
| `eof` | `eof { ... }`, the I/O object's end |
| `timeout n` | `within (n)` on `interact`, and a `timeout { ... }` clause |
| `-echo`, showing what is typed while it may still match | later, as `input echo($k)`; see below |
| `-nobuffer`, passing on what is typed while it may still match | left out: it defeats matching what is typed |
| `-reset`, the terminal's own mode while a body runs | always: see [The terminal](#the-terminal) |
| `-indices`, `interact_out` | the clause's name, as `try` binds one |
| `-i`, `-u`, spawn ids | none: one I/O object for a run, as [parity.md](parity.html) says |
| `null` | `input($k) 0x[00] { ... }` |
| `interp` | none: there is no Tcl interpreter to hand over to |

Table: expect(1)'s interact and this design

## The command

```
interact;

interact {
    input($_) 0x[1d] {              # Ctrl-], as telnet's escape
        println "escaped";
        break;
    }
    input($_) "~." { exit success; }
    output($_) "Connection closed" { break; }
    eof { println "the other end went away"; }
}

interact within (60) {
    timeout { send "keepalive" 0x[0d]; }
}
```

- **`interact;` alone** copies between the person and the I/O object,
  as `--interact` does, until the I/O object ends, then the script goes
  on.
- **`input` and `output` are the person's.** `input` is what the person
  at the terminal types, which goes to the I/O object; `output` is what
  the I/O object sends, which is shown to the person: the terminal's
  input and output, as the person sees them, and as expect(1) has them,
  whose patterns watch what the user types unless `-o` makes them watch
  the program's output. They aren't the I/O object's input and output,
  which `expect` reads and `send` writes: those are the other way round.
- **`input($name) pattern { ... }`** watches what the person types.
  What could still match is held back, not sent; once a pattern matches,
  what it matched is taken out of the stream, so the I/O object never
  sees it, and the body runs; once nothing can match, what was held is
  sent, as expect(1) does.
- **`output($name) pattern { ... }`** watches what the I/O object sends.
  It is shown to the person as it comes, and the body runs once a
  pattern matches. Holding output back would leave the person looking
  at a prompt that hasn't appeared.
- **Patterns search.** An `expect` pattern starts where the unconsumed
  input does; here a pattern may start anywhere in the stream, as if it
  began with `.*?`, as expect(1)'s `interact` patterns do. `^` isn't
  allowed in them, as there is no start to anchor to.
- **The name in parentheses** binds what the pattern matched for the
  body, as `try($name)` does; `$_` when nothing uses it. Both kinds of
  clause require it, as `try` does, so a pattern may start with a group.
- **Clauses are tried in the order written** among those that matched
  at the same byte, as a `match`'s tries are; an `input` and an
  `output` clause never compete, as they watch different streams.
- **`eof { ... }`** runs when the I/O object ends, then `interact` ends;
  without one, it just ends. **`timeout { ... }`** runs when nothing has
  come from either side for the `within` time, then the interaction
  goes on; without `within`, nothing times out. Each may name what came,
  as `eof($e)` does in `match`, and comes at most once, after the
  `input` and `output` clauses.
- **When the person's input ends,** as it does when standard input is
  a file rather than a terminal, `interact` ends, so the script goes on.
  This differs from `--interact`, which goes on showing what the I/O
  object sends, since the script has nothing after it.

## Leaving

- **`break;` in a body ends the `interact`,** and the script goes on
  after it. expect(1) uses `return`, but in expectb `return` leaves a
  procedure, as [procedures.md](procedures.html) describes, and `interact`
  is, like `loop`, a command that repeats until left, which `break`
  leaves. `return` in a body of an `interact` inside a procedure leaves
  the procedure, and the `interact` with it.
- **A body that doesn't `break`** returns to the interaction, as
  expect(1)'s does.
- **`$x = interact { ... }`** takes the value its `break` gives, as
  `$x = loop { ... }` does, so a script can say why it left:
  `input($_) "~." { break "quit"; }`. Without `$x =`, a `break` gives
  no value, as in a loop.
- **`exit`** in a body ends the run, as it does anywhere.
- **`expect continue`** isn't allowed in a body: there is no `expect`
  or `match` to continue.

## Inside a body

A body is any commands. It may `send`, `expect` and `match` on the I/O
object, print, and call procedures. While it runs, nothing is copied:
what the I/O object sends waits to be read by the body's `expect`s, or by
the interaction when the body ends, which shows it and matches the
`output` clauses against it then. What the person types waits too.

`expect_before` and `expect_after` don't apply to the interaction's own
matching, as in expect(1), but do apply to the `expect`s and `match`es in
its bodies, as anywhere.

## The terminal

- **The person is at standard input and output,** as for `--interact`
  and expect(1)'s `user_spawn_id`. With the `stdio` I/O object, standard
  input and output are the conversation, so the person is at
  `/dev/tty`, as for `expect_tty`; with neither a terminal there nor a
  separate standard input, `interact` fails.
- **Raw mode** is on while the interaction copies, so each key is sent
  as it is typed, and put back as it was while a body runs, so that a
  body's `print`, `expect_tty` and the like work as they do anywhere,
  and when `interact` ends, however it ends. This is expect(1)'s
  `-reset`, made the only behaviour: a body that wants raw input reads
  it with `expect_tty` instead.
- **Enter is a newline** for a `pipe`, as `--interact` makes it now.

## Memory

Everything is made before the run, so `interact` runs under
`--mem-alloc=parsing-only`:

- **The patterns are compiled with the script,** one program for the
  `input` clauses and one for the `output` clauses, and their matchers'
  thread lists are made with the others', as the
  [matching design](matching.html) has them.
- **What is held back** of what is typed is at most the longest match of
  an `input` pattern, which must therefore have one: an `input` pattern
  with no longest match, such as `"a" .*`, is a syntax error, as holding
  what the person types without end would stop them typing.
- **An `output` clause's name** keeps up to its pattern's longest match,
  or `config match_max` for one without, as an `expect` does.
- **The copy buffers,** one for each direction, are made by
  `Expectb::new`, sized for a read, rather than for each session as
  `--interact` makes its buffer now.

## `--interact`

`--interact` stays, and means `interact;` after the script's last
command, run only when the script completes, as now; its behaviour when
standard input ends first, showing what the I/O object sends until it
ends, is kept, as described above.

## Lexing and grammar

- **New keywords:** `interact`, `input` and `output`. A script that uses
  one as a bare word, as a `call` argument, would have to change; none
  of the words calls take today is one.
- **Grammar sketch:**

  ```
  interact-cmd ::= [ name "=" ] "interact" [ "within" "(" constant ")" ]
                   ( ";" | "{" clause* "}" )
  clause       ::= ( "input" | "output" ) "(" name ")" pattern block
                 | ( "eof" | "timeout" ) [ "(" name ")" ] block
  ```

## Implementation

| File | What changes |
|---|---|
| `libexpectb/src/lexer.rs`, `parser.lalrpop` | the keywords, `InteractCmd`, and `interact` as an assignment's source |
| `libexpectb/src/cmd.rs` | `Interact`, with its clauses and the slot its value goes in; resolving names, patterns and sizes as `Match` does; `break` reaching it as it reaches a `loop` |
| `libexpectb/src/interact.rs` | the session: polling both sides, the two matchers, holding back what is typed, raw mode on while copying and off while a body runs, the person at `/dev/tty` for `stdio`; `--interact` as the session with no clauses |
| `libexpectb/src/lib.rs` | the copy buffers and the matchers' room made by `Expectb::new` |
| `expectb-cmd/docs/expectb.1`, `libexpectb/docs/libexpectb.3` | `interact`, and `--interact` described through it |
| `docs/parity.md` | `interact` marked **Yes** |
| tests | in `expectb-cmd/tests/terminal.rs`, at a pseudo-terminal: an escape sequence that breaks out and the script going on, one held back and then sent when it stops matching, an `output` clause sending a reply, `eof`, `timeout`, a value from `break`, raw mode off in a body and back on after, `parsing-only` |

Table: The files that change

## How it was built

- **`libexpectb/src/interact.rs`** has the command, `Interact`, and its
  session, beside the session `--interact` still runs, which is
  unchanged.
- **What the I/O object sends goes through the input buffer** that
  `expect` reads from, a byte at a time, so a clause's commands see
  what came after its match: an `output` clause on a prompt can
  `expect` what follows it. The read is the one `expect` makes, with
  `config input_ber`'s errors and the log file, but what came is shown
  to the person by the session, not by `log_user`.
- **What the person types is held** while the input matcher has a
  thread that could still match it, and sent once the earliest of them
  starts after it; the matcher gained `earliest_start()` for that.
- **Patterns can't use names yet:** they are compiled with the script,
  and one that uses a name would have to be compiled as the script
  runs, as an `expect`'s is. A pattern written out does the same.
- **What the person types isn't logged,** and isn't paced or given
  errors as `send` is: it goes to the I/O object as it is typed.
- **The matchers' memory is counted** against `--max-match-memory`,
  with the `expect`s' and `match`es': each `interact`'s programs, and
  the two matchers of the room, sized for the largest `interact`, as
  one room serves them all.
- **The tests** run at a pseudo-terminal, with `cat` on a pipe as the
  program, under the default `--mem-alloc=parsing-only`, checked: an
  escape that leaves, what is held then sent, an `output` clause that
  replies, a value from `break`, `timeout`, `eof`, and `interact;`
  alone. The person at `/dev/tty` with the `stdio` I/O object, and the
  terminal's mode while a clause runs, aren't tested automatically, as
  the test's terminal is both.

## Settled in review

1. **The clause words are `input` and `output`,** from the person's
   side: what the person types, and what the I/O object sends them. The
   documentation explains which is which, with an example script; once
   a script has them right, they needn't be thought about again.
2. **`break` leaves an `interact`,** as it leaves a `loop`, and gives
   `$x = interact { ... }` its value, rather than expect(1)'s `return`,
   which in expectb leaves a procedure; so `return` in a body leaves the
   procedure the `interact` is in, and the `interact` with it.
3. **No `-echo` for now.** A key held back while it may still match an
   `input` pattern isn't shown until it is sent or matched, as escapes
   are usually one key, as Ctrl-], or short. `input echo($k) ...` can
   come later without changing a script; it must then avoid showing a
   key twice, once as it is echoed and again when the other end echoes
   what is sent, as expect(1)'s does.
4. **When the person's input ends,** which happens only when standard
   input isn't a terminal, `interact` ends and the script goes on, so
   keys can be fed to it from a file; `--interact`, with nothing after
   it, keeps showing what the I/O object sends until it ends.
