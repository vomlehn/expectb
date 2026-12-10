# Design: captures and names

Status: implemented, as expectb(1) describes, apart from the details
expectb(1) notes where the implementation differs.

This builds on the [matching design](matching.html). How names and
captures work, as a script writer needs to know it, will be described in
the expectb(1) man page once they are implemented.

## Goals

1. Let a script keep the bytes it received and use them later: send
   them back, expect them again or print them. Examples are a sequence
   number to echo, a session ID or a cookie.
2. Keep simple things simple. Capturing a whole match takes one
   `$name =`, or for a `try`, its name: every `try` names what it
   matched, as `try($p) "Password:"`, with `$_` when the script has no
   use for it, so that a group can follow the name without ambiguity.
3. Preclude nothing that XTCE will need. That means hierarchical names
   above all, and structure that comes from XTCE rather than from
   patterns.
4. Keep the memory a script needs known when it is parsed. The one
   exception is a capture the script explicitly allows to grow without
   limit.

## Names

A name starts with `$`. There are two forms:

| Form | Example | Holds |
|---|---|---|
| `$` followed by letters, digits and `_` | `$reply`, `$seq_2` | a name used by the script |
| `${` path `}` | `${/Spacecraft/Tlm/Header.SeqCount[2]}`, `${Tlm/Temp}` | an XTCE name: a container, meta-command or parameter |

Table: The two forms of a name

A bare name ends at the first character that isn't a letter, a digit or
`_`. So `$buf[01]` is the name `buf` followed by the hex string `0x[01]`,
and `$x.{2}` is `$x` followed by `.{2}`. Inside `${...}`, the characters
`/`, `.`, `[` and `]` belong to the name, so a path can use XTCE's
spelling: `/` between SpaceSystems, `.` for members of an aggregate and
`[n]` for elements of an array.

A `$` that isn't followed by a letter, a digit, `_` or `{` isn't a
name. In a pattern it is the end anchor of the
[matching design](matching.html#the-end-of-what-has-arrived), as in
`"#" " " $`, and anywhere else it is a syntax error.

The sigil means a name can never be confused with a keyword, so `$send`
and `$loop` are ordinary names. It also means a name can never be
confused with pattern syntax.

Every name in `${...}` belongs to XTCE, whether its path is absolute,
starting with `/`, or relative. A script's own names are always bare
names, so the two can't be confused, and a script name can never hide
an XTCE parameter. Hierarchy comes from XTCE, which is the only source
of it, so script names don't need any. How XTCE names are resolved,
relative ones included, is in the [XTCE design](xtce.html#names).

Text strings never interpolate names: in `"$x"`, the `$` is just a
character. There is no need to interpolate, because values and strings
written next to each other are joined, as in `println "seq " $seq;`
or `send "ID " $id 0x[0d 0a];`.

## Capturing

A capture is always the whole match: the raw bytes of what an `expect`
or a `try` matched, as expect(1)'s `$expect_out(0,string)`. A pattern is
searched for, as in expect(1), and what was skipped before the match is
consumed but not captured, so `try($p) "Password:"` captures
`Password:`; putting `.*?` in front makes the skipped bytes part of the
match. There are no capture groups. Parentheses only group,
as they do now. Structure inside a match will come from XTCE, which
says what the fields are and what they are called, so patterns don't
add a second, overlapping hierarchy.

```
$reply = expect "OK" .{0,64}? 0x[0d 0a];

match {
    try($status) 0x[10:f0] .{3} { println $status; }
    try($_) "ERR" { exit failure; }
}
```

- `$name = expect pattern;` matches as `expect` does and binds `$name`
  to the bytes matched. If nothing matched, `$name` is `nomatch`,
  `timeout` or `eof` instead (see
  [The value of an expect or a match](#the-value-of-an-expect-or-a-match)).
- `try($name) pattern { ... }` binds `$name` to the bytes the try
  matched, if that try wins.

A capture holds the bytes the pattern *matched*, not the bytes the
command *consumed*. The command may consume more, under the rule in
[What is consumed](matching.html#what-is-consumed). With `"ab" ( "cd" )?`
given `abcx`, the capture is `ab`, even though the `c` is consumed too.

## Scope and lifetime

Names are scoped to blocks, and every use of a name is checked when the
script is parsed:

- A name bound by `$name = ...;` lives from that command to the end of
  the block it is in.
- A name bound by `try($name) ...` lives only in that try's block.
- Assigning to a name that is already bound, in the same block or one
  around it, changes that binding, as expect(1) sets a variable. Only an
  assignment with a type binds a name anew where it is already bound,
  and only in an inner block, where the new binding hides the outer one
  until that block ends: the type shows that it may. Binding a name a
  second time in one block, or a `try($name)` or clause name that would
  hide one, is a parse error that says to use another name. `$_` is
  never bound, so it may be used for any number of tries and clauses,
  and can't be read. (At first these all bound the name anew, and
  `--overrides` said what to do about hiding; that was changed in
  November 2026, as a flag far from the script changed its meaning.)
- Using a name that isn't bound at that point is a parse error.

This follows from your rule that a try that doesn't win is discarded.
Its name exists only inside a block that never runs, so no command can
ever see a name that wasn't set. There is no "unset" value to handle at
run time.

## The value of an expect or a match

A capture that lives only inside its try is often enough. Sometimes,
though, the script needs the result after the `match`: "whichever reply
came, keep it". So a `match` can be assigned too:

```
$reply = match {
    try($_) "OK" .{0,64}? 0x[0d 0a] { }
    try($_) "ERR " 0x[30-39]+ 0x[0d 0a] { println "error"; }
}
if $reply == timeout {
    eprintln "no reply";
    exit failure;
} else if $reply == nomatch {
    $got = call received($reply);
    eprintln "unexpected reply: " text($got);
    exit failure;
}
send $reply;
```

An assigned `expect` and an assigned `match` give the same set of
values. Every value has a kind, and the bytes that go with it:

| Kind | When | Its bytes |
|---|---|---|
| bytes | a pattern matched | what it matched; for a `match`, what the winning try matched |
| `nomatch` | every pattern failed on the bytes that came | the bytes looked at, up to the one that made the last pattern fail |
| `timeout` | the time, or the `-r` retries, ran out before anything matched | the bytes looked at before then |
| `eof` | the other end closed the connection before anything matched | the bytes looked at before then |

Table: The kinds of value

The kinds are separate outcomes, so none of them has to be told apart by
its bytes: a match is never confused with `nomatch`, and `nomatch` is
never confused with `timeout` or `eof`. This is the same information
expect(1) gives with its `timeout` and `eof` patterns and
`expect_out(buffer)`. expect(1) has no `nomatch`, because its patterns
are unanchored and it keeps waiting; expectb's patterns are anchored,
so they can fail outright.

- **A match wins.** If a pattern had matched by the time the command
  was cut short, the command gives what it matched. `timeout` and `eof`
  mean that nothing matched, and that the input stopped before every
  pattern had either matched or failed.
- **`otherwise` is optional,** and runs only for `nomatch`. In an
  assigned `match` it runs before the name is bound, so it can report
  the failure or `exit`. If it finishes normally, the name is bound to
  `nomatch`, as it is when there is no `otherwise`. A timeout or end of
  input gives `timeout` or `eof`, and doesn't run `otherwise`.
- **The bytes of `nomatch` are the bytes consumed.** The byte that made
  the last pattern fail is not consumed, under the rule in
  [What is consumed](matching.html#what-is-consumed), so it is left for
  the next command and isn't part of the value. If the very first byte
  fails, the bytes are empty, but the kind is still `nomatch`.
- **A pattern that can match nothing is allowed.** The kind says what
  happened, so an empty match, from `"a"?` for example, is a match of
  kind bytes, and isn't confused with anything else.
- **The value of a match is the bytes matched by the try that won.**
  There is no way for a try to give some other value.
- **Commands that aren't assigned are unchanged.** A bare `expect`
  exits with a failure status on any outcome but a match. A bare
  `match` runs `otherwise` when nothing matched, the time ran out or
  the input ended, or goes on to the next command if it has no
  `otherwise`. A script only gets `nomatch`, `timeout` and `eof` by
  assigning, so it is choosing to handle them.

### `nomatch`, `timeout` and `eof`

- **They are words,** like `0x[]`, written where a value can go, mostly
  in conditions: `if $x == timeout { ... }`. They become keywords.
  Names start with `$`, so none can clash with a name, and no function
  can be given any of these names.
- **Comparing tests the kind.** `$x == timeout` is true when `$x` is of
  kind `timeout`, whatever its bytes. A value of one of these kinds
  equals only its own word: `nomatch` is never equal to `timeout`, to
  `0x[]` or to any bytes. Comparing bytes with bytes stays exact.
- **`received` gives the bytes of any kind.** `$b = call received($x);`
  binds `$b` to the bytes that go with `$x`, as a value of kind bytes,
  so they can be sent, printed or compared like any other. For a value
  that is already of kind bytes, it is the value itself. It is
  described with the other functions in
  [conditions.md](conditions.html#the-bytes-that-came).
- **They aren't bytes.** Using a value of kind `nomatch`, `timeout` or
  `eof` where bytes are needed, as in `send $x;`, as an atom in a
  pattern, joined with other pieces or as a function's argument other
  than `received`'s, or in `text()`, is an error when it happens,
  giving the line and the value: "`$x` is timeout, not bytes". That
  keeps a script from sending half a reply by mistake: to use those
  bytes, it says so with `call received(...)`. Checking this when the script is
  parsed would need the parser to follow every path to see that the
  value had been tested first, which is a lot of complexity for little
  gain.
- **Copying and printing work.** `$y = $x;` copies the kind and the
  bytes. `println $x;` and `text($x)` print the kind's word followed by
  the bytes, as in `timeout 0x[4f 4b]`.

`-r` retries running out counts as `timeout`. Both mean that expectb
gave up waiting, and a script almost always does the same for each:
tries again or fails. A script that does need to tell them apart can
make only one of them possible, with `-r none` or `-t none`. If a
separate kind turns out to be needed, it can be added later as another
word without changing what any script does.

`break` keeps its meaning of leaving the innermost loop, even from
inside a `try`. A `match` inside a `loop` is the usual shape of a
protocol script, so making `break` give a `match` its value would make
`break $x` in a try ambiguous.

### The value of a loop

A `loop` can be assigned too. Its value is the one its `break` gives:

```
$reply = loop {
    send "status\r\n";
    match {
        try($_) "READY" 0x[0d 0a] { break "ready"; }
        try($_) "BUSY" 0x[0d 0a] { sleep 1; }
        try($e) "ERR " .{0,64}? 0x[0d 0a] { break $e; }
    }
}
```

- **`break value;`** leaves the innermost loop, as `break;` does, and
  gives that loop the value. The value is anything a value can be:
  hex and text strings and names, joined.
- **In an assigned loop, every `break` that leaves it gives a value.**
  A plain `break;` there is a parse error, so the loop's value is always
  defined. A `loop` only ends by a `break` or by `exit`, so there is no
  other way out to give a value for.
- **In a loop that isn't assigned, `break value;` is a parse error,**
  since the value would go nowhere.
- **Kinds and types carry over.** A `break $r;` where `$r` is `timeout`
  gives the loop the value `timeout`, with its bytes. When values have
  XTCE types, every `break` of one loop must give the same type, which
  is checked when the script is parsed.
- **Memory.** The loop's value is stored like any name's: its storage is
  as long as the longest value any of its `break`s can give, allocated
  with everything else.
- **`break` in a `try`** gives the loop its value, not the `match`, as
  above: a `match`'s value is always the winning try's match.

## Using values

For now every value is a byte string. Nothing about endianness,
signedness or multi-byte numbers is decided until the XTCE work.

| Where | Meaning |
|---|---|
| `send $x;` | send the bytes. A name can be mixed with literals: `send 0x[02] $x 0x[03];` |
| `expect $x;`, or `$x` anywhere in a pattern | an atom matching exactly those bytes, like a literal |
| `println $x;` | print the bytes in hex, as described below |
| `$y = $x;` | copy a value |

Table: Where a value can be used

### Patterns held in names

A pattern can be bound to a name, and used wherever a pattern goes, as
expect(1) scripts keep a pattern in a variable and match with
`-re $prompt`:

```
$prompt = pattern ( "%" | "#" | "$" ) " " $;  # at the end, as in expect(1)

expect .*? $prompt;
match {
    try($_) .*? $prompt { break; }
    try($_) .*? "incorrect" { exit failure; }
}

$prompt = pattern "> ";              # from here on, this one is used
expect .*? $prompt;
```

- **`pattern` binds a pattern,** written in the pattern syntax of
  `expect` and `try`. In a pattern, a name bound this way matches its
  pattern, where a name bound to bytes matches exactly those bytes.
- **It is reused wherever the name is in scope,** as expect(1) reuses
  the regular expression it compiled from a variable until the
  variable's value changes. Names are scoped to blocks and every use is
  checked when the script is parsed, so at each use the parser knows
  which `pattern` binding is meant. Each pattern is compiled once, with
  the rest of the script, and every command that uses the name runs that
  compiled pattern. A name can't be bound to a second pattern in the
  same block; another pattern takes another name.
- **Patterns are only written in the script.** expect(1) can compile a
  regular expression from a string it read while running. expectb can't,
  since compiling while running would allocate; a pattern is written in
  the script, and compiled when the script is parsed.
- **A pattern isn't bytes.** Sending one, comparing one or using it as
  a function's argument is a parse error, since the parser knows which
  names hold patterns. Printing one prints the pattern as it is
  written, as expect(1) prints the string a pattern is held in.
- **Memory.** A command that uses a pattern name includes that pattern
  in its program, so the pattern counts against `--max-match-memory`
  in each command that uses it, as if it were written there.
- **Lexing.** `pattern` becomes a keyword.

### Printing

`print`, `println`, `eprint` and `eprintln` take names as well as text
strings, and print a value as its bytes in hex:

- each byte is two lowercase digits, `0a` and not `a` or `0A`;
- the bytes are separated by spaces and written inside brackets, as in
  script syntax and in expectb's error messages;
- an empty value prints as `0x[]`.

To print a value that is text as text, use `text()`, described in
[conditions.md](conditions.html#printing-a-value-as-text).

```
println "status " $status;    # prints: status 0x[12 34 56]
```

Much richer formatting is planned, probably in the style of either
Rust's `print!()` or C's `printf()`, but not both. To keep that open
without changing what existing scripts do:

- **Text strings stay literal.** Names are never interpolated, since
  putting a value next to a string joins them, so `"$x"` prints exactly
  those characters.
- **A lone `{`, `}` or `%` is not allowed in print strings.** That is,
  strings given to `print`, `println`, `eprint` and `eprintln`; it is
  already enforced by the parser. `{{` prints `{` and `}}` prints `}`,
  each on its own, with no balancing of `{` against `}`: `"{{{{"` prints
  `{{` and `"}}{{"` prints `}{`. `\%` prints `%`. So no
  existing script can contain a bare Rust-style `{}` or C-style `%`, and
  the formatting syntax, whichever it is, can go into these same strings
  later without changing what any script prints.
- **`\%` is temporary.** It will be withdrawn once the formatting is
  decided; with C-style formatting, `%%` would take its place. It is an
  escape only in print strings, so withdrawing it can't break any data.
- **Data strings are unaffected.** In `send` and `expect` strings the
  three characters are ordinary bytes, `{{` is two bytes, and `\%` is
  an invalid escape, since protocol data such as JSON needs braces.

## Memory

### Captures with a known maximum length

Most captured patterns have a longest possible match that can be worked
out when the script is parsed, the same way program sizes are. Then:

- **While matching:** each command that captures copies the bytes it
  looks at into a capture buffer. It stops copying once it reaches the
  longest match any of its capturing horns can have. When the command
  is decided, the capture is the first `len` bytes of the buffer,
  where `len` is the winner's match length. Because every pattern is
  anchored at the start of the unconsumed input, a match always starts
  at the first byte.
- **Storage for names:** each name gets storage as big as the longest
  value that can be bound to it. That is the longest match of its
  pattern, the longest match of any try in an assigned `match`, or the
  longest value copied into it. The bytes of `nomatch`, `timeout` or
  `eof` are never longer than that longest match, because a byte is
  only consumed while some pattern could still match it, so they need
  no more storage.
- **Counted against the limit:** both of these are added to
  `--max-match-memory`, and are reported by `-v` along with the rest.

So `$reply = expect "OK" .{0,64}? 0x[0d 0a];` costs a 68-byte capture
buffer and 68 bytes for `$reply`. A script with no captures costs
nothing more than it does today.

### Captures of a pattern with no longest match

`$line = expect .*? 0x[0d 0a];` has no maximum length. As in
expect(1), whose `$expect_out` keeps at most `match_max` bytes, such a
capture keeps at most a limit. More than that with nothing matched is
an overrun, which cuts the command short as a timeout does, as
expect(1)'s `full_buffer` pattern catches:

```
$line = expect .*? 0x[0d 0a];            # up to the default, 2000
$line = expect max 200 .*? 0x[0d 0a];    # up to 200
$line = expect max unbounded .*? 0x[0d 0a];
try($body) .*? 0x[0d 0a 0d 0a] { ... }  # the match's limit
$reply = match max 4096 { ... }
```

- The default is `RunOptions::match_max`, `--match-max` on the command
  line, 2000 unless set, as expect(1)'s `match_max`. It applies only to
  a pattern with no longest match; one with a longest match keeps all
  it matches, unless the command's own `max n` is smaller.
- `max n`, after `expect` or `match` with `within` and `peek`, sets the
  command's own limit, for its value, its `try` captures and the names
  its clauses bind. `max unbounded` keeps everything.
- An overrun gives the command's value, or the name its `overrun`
  clause binds, the kind `overrun`, with all that came; a bare `expect`
  fails. The byte that overran is left for the next command. A script
  is told, rather than silently given less.
- A name an `expect_before` or `expect_after` clause binds keeps to the
  default, whatever the command's limit, so it may lose its oldest
  bytes; it is then marked truncated, which `call truncated($x)` gives
  as `true` or `false`. A copy of it, or a value joined from it, is
  marked too.
- Under `--mem-alloc=parsing-only`, a limit is room made before the run,
  so a capture with a limit runs without allocating, and one with
  `max unbounded` is refused, with its line.

The first version of this design made such a capture a parse error
unless marked `unbounded`. That kept memory fixed, but every script
scanning with `.*?` had to say so, where expect(1) just works; a
default limit, with an overrun to tell, keeps memory fixed and the
simple case simple. An earlier version dropped the oldest bytes beyond
the limit and went on, as expect(1) does without `full_buffer`, with
`truncated()` to tell afterwards; an overrun, which ends the command as
`timeout` and `eof` do, treats `expect` and `match` alike.

### What a clause sees

A `timeout`, `eof` or `otherwise` clause may name what the command took
in, as `timeout($t) { ... }`: `$t` is of the kind `timeout`, `eof` or
`nomatch`, with the bytes that came, which `call received($t)` gives.
That is what expect(1) keeps in `$expect_out(buffer)`. An assigned
`match` binds its own name before its clauses, so they can use it too.
There is no `received()` with no argument: what the last command took
in isn't kept anywhere a later command can find it, so nothing is
shared between commands.

## XTCE

How captured bytes are decoded into XTCE parameters, with `pack`,
`unpack` and `match` over a value, is in the
[XTCE notes of the matching design](matching.html#two-levels-recognising-bytes-then-decoding-them).

- **Names.** XTCE parameters are named by their own paths in
  `${...}`, absolute or relative. A script's own names are bare and
  block-scoped. Fields of a
  captured container won't be named under the capture, as in
  `$pkt/SeqCount`: that would make the capture name a second root of
  the hierarchy.
- **Structure.** A capture is raw bytes, which is what XTCE treats as
  primary. Decoding a container into parameters, with their sizes,
  orders and calibrations, belongs to the XTCE work, not to patterns.
- **Lengths.** A capture of a container whose length comes from a
  length field will be bounded by that field's size. That fits the
  first kind of capture above, with no limit needed.

## Settled in review

- There is no `yield`. The value of an assigned `match` is the bytes the
  winning try matched.
- A capture with no longest match keeps up to `max n`, or the default
  `match_max`; more than that with nothing matched is an `overrun`, as
  `timeout` and `eof` are; `max unbounded` keeps them all.
- Values print as lowercase two-digit hex bytes, for now. Richer
  formatting will come later, in the style of either Rust's `print!()`
  or C's `printf()`.
- Text strings never interpolate names; values next to strings are
  joined instead.
- An assigned `expect` and an assigned `match` give the same set of
  values. A value has a kind, bytes for a match or `nomatch`, `timeout`
  or `eof`, and the bytes that go with it. The kinds are separate
  outcomes, and `call received(...)` gives the bytes of any kind. This replaces
  two earlier rules: that an assigned `match` must have an `otherwise`,
  and that only `otherwise` can produce the empty value.
- A lone `{`, `}` or `%` is forbidden in print strings, reserving them
  for formatting. `{{` and `}}` print braces, and `\%` prints `%` until
  the formatting is decided.
- A pattern can be held in a name, bound with `pattern`, and is reused
  until the name is bound again, as expect(1) does with `-re $prompt`.
- An assigned `loop` takes its value from `break value;`, and every
  `break` that leaves it must give one.
- Following expect(1), where it has an answer:
  - a `match` that isn't assigned runs `otherwise` when it times out or
    reaches the end of the input, as expect(1) runs its `timeout` or
    `eof` body, or carries on when it has none;
  - there is no word for "it matched"; a script tests for `nomatch`,
    `timeout` and `eof`, or compares the bytes it wants.
