# Typed variables and expressions

Status: implemented, but for XTCE types and the points under
[Implementation](#implementation).

This design adds numbers with types, Rust-like operators, arrays and
indexing to expectb scripts, so that a script can compute a sequence
number, a length or a checksum field rather than only send and expect
bytes. It is written to be compatible with the XTCE work in
[xtce.md](xtce.html), which will supply most real types, and with the
rule in [allocation.md](allocation.html) that every value's size is known
before a script runs.

## Goals

1. **Simple things stay simple.** A script that doesn't use types
   doesn't change: `$x = 0x[02] $body 0x[03];` still joins bytes,
   and `send $x;` still sends them.
2. **Rust-like syntax.** Where expectb needs operators, types,
   conversions or arrays, it spells them as Rust does, unless that would
   fight the byte-joining syntax scripts already use.
3. **Sizes known when parsed.** Every typed value has a fixed size, and
   every array a fixed length, so expressions never allocate and fit
   `--mem-alloc=parsing-only` with no exceptions.
4. **XTCE first.** A type is either one of a few built-in ones or an XTCE
   type, named by its path. Nothing here may make XTCE's parameter types,
   encodings, aggregates or arrays hard to add later.

## What there is now

Values are bytes, with a kind (bytes, `nomatch`, `timeout`, `eof`), or a
number or `none` from `config`, or a pattern. Pieces written next to each
other are joined, as in `send "id " $id 0x[0d 0a];`. Byte strings say
their base, `0x[..]`, `0d[..]` or `0b[..]`, so that a bare `[ ]` is
free for arrays and indexing, which this design gives it.

## Declaring a type, and assigning

The `$` already marks a binding, so no `let` is needed. A type follows
the name after `:`, as in Rust:

```
$seq: u16be = 0;                  # big-endian when sent
$temp: /SC/Tlm/TempType = 21.5;   # an absolute XTCE type
$mode: ModeType = 2;              # relative, from the enclosing space_system
$raw = 0x[01 02];               # untyped: bytes, as now
$c = $temp as i32;                # a conversion, giving an i32
```

- **Types appear only after `:` and after `as`.** Neither is a place an
  expression can be, so a type is written bare, with no `${...}`, even
  as a path with `/`, and even once `/` means division. `${...}` stays
  for XTCE parameter *instances*, which are values and appear in
  expressions.
- **Built-in types** are Rust's primitive names: `u8`, `u16`, `u32`,
  `u64`, `i8`, `i16`, `i32`, `i64`, `f32`, `f64` and `bool`, plus
  `bytes`, for today's untyped values. Each number wider than a byte
  also comes with a byte order, as `u16be` and `u16le`, `f32be` and
  `f32le` and so on; see [Numbers as bytes](#numbers-as-bytes). A
  script that doesn't use XTCE still has numbers.
- **XTCE types** come from the XTCE document the script is run with, and
  carry what XTCE says: size, encoding, byte order and range.
  A calibrated type is its physical value: see
  [xtce.md](xtce.html#calibrators).
- **An assignment with a type binds the name anew,** as Rust's
  `let x: T` shadows an earlier `x`, but only in a block inside the one
  where the name is bound: binding it twice in one block is an error, as
  is binding a variable given to the script again. One without a type
  changes the
  binding in scope, as expect(1) sets a variable, so a loop can count;
  where there is none, it binds the name, with the type of its value:
  bytes stay bytes, and `$n = $seq + 1;` is a `u16be`. A name declared
  with a type keeps it, and a value assigned to it later is given it.
  (This was settled after the first review: at first every assignment
  bound the name anew, which left a loop no way to count.)
- **Literals:** integers in decimal, `0x` hex or `0b` binary, with `_`
  allowed between digits, as in Rust; floats as `21.5` or `1e-3`. An
  integer literal fits the type it meets; alone, as in `$x = 5;`, it is
  an `i64`, and a float literal an `f64`. Rust makes a lone integer an
  `i32`; expectb differs because protocol fields are often `u32`, which
  an `i64` holds and an `i32` doesn't. Rust's suffixes (`5u16`) aren't
  needed while annotations do the job.
- **Assignment operators** are Rust's: `+=`, `-=`, `*=`, `/=`, `%=`,
  `&=`, `|=`, `^=`, `<<=` and `>>=`. Each is shorthand for an
  assignment, so `$seq += 1;` means exactly `$seq = $seq + 1;`, which
  changes `$seq`. They are expect(1)'s `incr`, written the Rust way.

## Operators

Rust's operators, with Rust's precedence, highest first:

| Operators | Meaning |
|---|---|
| `$a[i]`, `$a.field` | indexing, and a member of an XTCE aggregate |
| `-x`, `!x` | negation, logical or bitwise not |
| `as` | conversion |
| `*` `/` `%` | multiply, divide, remainder |
| `+` `-` | add, subtract |
| `<<` `>>` | shifts |
| `&` | bitwise and |
| `^` | bitwise exclusive or |
| `\|` | bitwise or |
| `==` `!=` `<` `<=` `>` `>=` | comparisons, giving a `bool` |
| `&&` | logical and, short-circuit |
| `\|\|` | logical or, short-circuit |
| *space* | joining, as now |

Table: The operators, highest precedence first

- **Both sides of an arithmetic operator must have the same type,** as
  in Rust; `as` converts. A literal takes the other side's type. Byte
  order is part of the type, so `u16be + u16le` is an error, and
  `$a + $b as u16be` converts one side.
- **A call is an expression.** `call f(...)` gives a value wherever an
  expression can go, as in `$c = call crc16_ibm_3740($x, be) ^ 0xffff;`.
  The `call` keyword stays, so a function name is never mistaken for a
  word or a type.
- **Overflow and division by zero are errors** when they happen, ending
  the command as a failed `expect` does, as Rust's debug builds do.
  Wrapping arithmetic, which CRCs and counters sometimes want, can come
  later as functions. An overflow on assignment whose value is a
  constant is found sooner, as the script is parsed, and its message
  says that not every overflow can be.
- **`if` takes a `bool`,** so `if $n > 3 { ... }` works, and today's
  `if $a == $b` is a comparison giving one. `true` and `false`, already
  keywords, are `bool` literals.
- **There is no `+` on bytes.** Joining stays juxtaposition, and `+`
  only adds numbers, so `"a" + "b"` is an error rather than a second way
  to join.

### Joining beside operators

Joining by juxtaposition stays, with one rule: an operator always
continues an expression, and a space separates pieces only between
complete expressions. So

```
send "id " $n + 1 0x[0d 0a];
```

sends three pieces: `"id "`, the value of `$n + 1`, and `0x[0d 0a]`.

- Joining binds loosest of all, below `||`.
- The one clash is unary minus: `$a -1` is a subtraction. To join a
  negative number, write `$a (-1)`. An expression may start with `-`
  only as the first piece, or inside parentheses.
- Parentheses group as usual: `send ($n + 1) * 2;`.
- Joining is only allowed where bytes are wanted: in `send`, in an
  untyped assignment, in a call's argument and in print commands. Every
  piece must then be bytes, or a typed value that has a byte encoding,
  as the next section says.

## Numbers as bytes

A number joined to bytes, or sent, needs a size and a byte order. Both
are part of its type, so a value says how it is sent where it is
declared, not at every `send`.

```
$seq: u16be = 0;
send "seq " $seq 0x[0d 0a];      # sends 2 bytes, big-endian
$len = $hdr[2..4] as u16be;        # 2 bytes read as a big-endian u16
```

- **An XTCE type has both,** from its encoding, so a value of one joins
  as its encoded bytes: `send ${/SC/Cmd/SetMode};` sends the parameter
  as XTCE encodes it. A built-in type with an order works the same way.
- **A built-in type without an order,** such as `u16`, is for numbers
  that are only computed. Joining or sending one is an error, which
  catches a forgotten byte order when the script is parsed. `u8`,
  `i8` and `bool` are one byte, need no order and have no `be` or `le`
  forms.
- **Changing the order** is a conversion: `$n as u16le`.
- **Bytes become a number** by conversion to a type with an order, as
  `$hdr[2..4] as u16be`. A byte string of the wrong length for the
  type is an error when the script is parsed, if its length is known
  then, and when it runs otherwise.
- This follows XTCE, where the byte order is part of a type's encoding,
  so built-in and XTCE types behave alike. Rust's `to_be_bytes()` would
  have brought in method calls for this alone.

## Arrays and indexing

- **Array literals** are Rust's: `[1, 2, 3]`, with commas. Their length
  is fixed, and every element has the same type, as in `[u16; 3]`, the
  type of a three-element `u16` array.
- **Indexing** is `$a[i]`, and a range `$a[i..j]` gives a slice, with
  `..=` for an inclusive end. Bytes can be indexed too: `$buf[0]` is a
  `u8`, and `$buf[2..4]` is bytes.
- **An index out of range is an error** when it happens, or when the
  script is parsed, if both the index and the length are known then.
- **XTCE arrays and aggregates** use the same syntax:
  `${/SC/Tlm/Attitude.q}[2]`, or `$att.q[2]` for a script variable of
  that aggregate type.
- **Slice bounds may be any expression,** as `$buf[0..$n]`. A slice is
  never longer than the value it is cut from, whose size is known when
  the script is parsed, so the slice's room is that value's room, and
  no longest length needs to be written. Bounds out of range are an
  error when the slice is taken.

## Where expressions can appear

| Place | What it takes |
|---|---|
| `$x = ...;`, `$x: T = ...;` | any expression; joined pieces if untyped |
| `send`, print commands | joined pieces, each an expression |
| `if`, `else if` | a `bool` expression |
| a call's arguments | expressions, joined pieces for byte arguments |
| inside other expressions | `call f(...)`, as a value |
| `break value;` | any expression |
| `within`, `max`, `sleep`, `{n,m}` in patterns | a constant expression: literals, and variables given to the parser |

Table: Where expressions can appear

Constant expressions are worked out when the script is parsed, so
`max $limit * 2` is fine when `$limit` comes from `--var`, and keeps
memory fixed.

Patterns don't take expressions: a name in a pattern still matches the
bytes it holds, or the pattern it holds. Matching a computed value means
computing it first: `$want = $n as u16be; expect $want;`.

## Memory

Every built-in type has a fixed size, an XTCE type's size is known from
its encoding or bounded by its length field, and every array has a
fixed length, so each name's room is known when the script is parsed,
as [allocation.md](allocation.html) needs. Expressions are worked out
into room made before the run: a value too big for its type is an
overflow error, never a bigger buffer.

## Grammar sketch

```
assignment ::= name [ ":" type ] assign-op source ";"
assign-op  ::= "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|="
             | "^=" | "<<=" | ">>="
type       ::= builtin-type | path | "[" type ";" number "]"
path       ::= [ "/" ] word ( "/" word )*
expr       ::= expr binop expr | unop expr | expr "as" type
             | expr "[" expr [ ".." [ "=" ] expr ] "]" | expr "." word
             | "(" expr ")" | literal | name | xtce-name | byte-string
             | text-string | "[" [ expr ( "," expr )* ] "]"
             | "call" word "(" [ args ] ")"
pieces     ::= expr+
```

`builtin-type` includes the ordered forms, such as `u16be`. A type is
only allowed with `=`, since the other assignment operators keep the
type the name has.

## Implementation

expectb(1) describes what is implemented. It follows this design,
with these differences and gaps:

- **XTCE parameter types** follow `:` and `as`, as proposed, with an
  XTCE document. A name declared with one holds the built-in type a
  parameter of the type is held as, a number type with its byte order,
  bytes, or an array of numbers, and every value given it, then or
  later, is checked to be one of the XTCE type, through the `Xtce`
  trait's `check_value()`, which tcsxtce-parse's `encode` does without
  allocating: a constant when the script is parsed, and another when it
  is given. `as` to an XTCE type checks a number against the range of
  the type it is held as before converting it, so one outside it, as
  65538 for a type held as `u16be`, is an error rather than wrapped as
  `as` to a built-in type would wrap it, which could give a value of the
  XTCE type by chance. After `as`, a path starts with `/`, which the
  lexer reads as one token, or is a single name, relative to the
  enclosing `space_system`, so that `$x as /SC/T / 2` still divides; a
  relative path with a `/` in it, as `as Tlm/TempType`, would be read
  as division. Aggregate types aren't values a name can hold, and
  calibrated types are their physical values. See
  [xtce.md](xtce.html#implementation)
  for containers, `${...}` and `.field`.
- **Arrays are of numbers only,** one dimension; an array of arrays is
  an error for now.
- **`within` and `max` take a constant in parentheses,** as
  `within (2 * 60)`, because a pattern follows them and `^` would
  otherwise be both an anchor and exclusive or. `sleep` takes one bare.
  A constant is made of numbers, operators and the variables given to
  the script, a variable given as text being a number if its text is
  one. A repetition count is a constant in parentheses, as
  `.{($n), ($n * 2)}`, as a block never starts with `(`.
- **Dividing a float by zero isn't an error,** as in Rust: it gives an
  infinity or NaN. Only integer division by zero is.
- **A joined comparison needs parentheses.** Joining binds loosest, so
  `if $a "llo" == "hello"`, which compared joined bytes before, is now
  an error, and is written `if ($a "llo") == "hello"`.
- **A sign is no longer part of a number:** `-1` is negation applied to
  1, and `+1`, which Rust has no unary `+` for, is an error.
- **Sizes settle over passes.** An assignment may widen a name that
  something before it, as in a loop, has already used, so the script is
  resolved again, each name starting at the widest the pass before
  found, until nothing widens. A name still growing after eight passes,
  as one a loop joins more to each time, has no limit, and
  `--mem-alloc=parsing-only` refuses the script.
- **The grammar reads a value as a run of operands and operators,** and
  a precedence parser in the grammar's helpers sorts them into pieces,
  as LALR(1) can't tell `$a -1` from `$a (-1)` otherwise.

## Settled in review

1. **Byte order for built-in numbers** is part of the type, as `u16be`
   and `u16le`, rather than `$n as be` or Rust's `to_be_bytes()`.
2. **Calls are expressions,** written with `call`.
3. **A lone integer literal is an `i64`,** unlike Rust's `i32`.
4. **Slices of run-time length** need no extra syntax: their room is
   the room of the value they are cut from. The proposed
   `$buf[0..$n; 64]` is dropped.
5. **Assignment operators** are added, each shorthand for an
   assignment.
6. **Calibrations** were first left out, as expectb works at lower
   protocol layers; since 2026-12-04 a calibrated value is its physical
   value, and `.raw` its value as sent (see
   [xtce.md](xtce.html#calibrators)). `as` only converts between
   types.
7. **Assignment changes the binding in scope,** unless it gives a type,
   which binds the name anew; settled after the first, so that a loop
   can count.
