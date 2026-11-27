# Typed variables and expressions

Status: proposed, for review. Nothing here is implemented.

This design adds numbers with types, Rust-like operators, arrays and
indexing to expectb scripts, so that a script can compute a sequence
number, a length or a checksum field rather than only send and expect
bytes. It is written to be compatible with the XTCE work in
[xtce.md](xtce.md), which will supply most real types, and with the
rule in [allocation.md](allocation.md) that every value's size is known
before a script runs.

## Goals

1. **Simple things stay simple.** A script that doesn't use types
   doesn't change: `$x = hex [02] $body hex [03];` still joins bytes,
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
other are joined, as in `send "id " $id hex [0d 0a];`. Byte strings say
their base, `hex [..]`, `dec [..]` or `bin [..]`, so that a bare `[ ]` is
free for arrays and indexing, which this design gives it.

## Declaring a type, and assigning

The `$` already marks a binding, so no `let` is needed. A type follows
the name after `:`, as in Rust:

```
$seq: u16 = 0;
$temp: /SC/Tlm/TempType = 21.5;   # an absolute XTCE type
$mode: ModeType = 2;              # relative, from the enclosing space_system
$raw = hex [01 02];               # untyped: bytes, as now
$c = $temp as i32;                # a conversion, giving an i32
```

- **Types appear only after `:` and after `as`.** Neither is a place an
  expression can be, so a type is written bare, with no `${...}`, even
  as a path with `/`, and even once `/` means division. `${...}` stays
  for XTCE parameter *instances*, which are values and appear in
  expressions.
- **Built-in types** are Rust's primitive names: `u8`, `u16`, `u32`,
  `u64`, `i8`, `i16`, `i32`, `i64`, `f32`, `f64` and `bool`, plus
  `bytes`, for today's untyped values. A script that doesn't use XTCE
  still has numbers.
- **XTCE types** come from the XTCE document the script is run with, and
  carry what XTCE says: size, encoding, byte order, range and
  calibration.
- **Each assignment binds the name anew,** as each does now, so a type
  belongs to that binding, as Rust's `let x: T` shadows an earlier `x`.
  An assignment without a type takes the type of its value: bytes stay
  bytes, and `$n = $seq + 1;` is a `u16`.
- **Literals:** integers in decimal, `0x` hex or `0b` binary, with `_`
  allowed between digits, as in Rust; floats as `21.5` or `1e-3`. An
  integer literal fits the type it meets; alone, it is an `i64`, and a
  float literal an `f64`. Rust's suffixes (`5u16`) aren't needed while
  annotations do the job.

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

- **Both sides of an arithmetic operator must have the same type,** as
  in Rust; `as` converts. A literal takes the other side's type.
- **Overflow and division by zero are errors** when they happen, ending
  the command as a failed `expect` does, as Rust's debug builds do.
  Wrapping arithmetic, which CRCs and counters sometimes want, can come
  later as functions.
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
send "id " $n + 1 hex [0d 0a];
```

sends three pieces: `"id "`, the value of `$n + 1`, and `hex [0d 0a]`.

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

A number joined to bytes, or sent, needs a size and a byte order.

- **An XTCE type has both,** from its encoding, so a value of one joins
  as its encoded bytes: `send ${/SC/Cmd/SetMode};` sends the parameter
  as XTCE encodes it.
- **A built-in type has a size but no byte order.** The proposal is
  that joining or sending a built-in number other than `u8` or `bool` is
  an error until it says its order, written as a conversion to a byte
  type: `$n as be` or `$n as le`, giving its bytes. So
  `send "seq " $seq as be hex [0d 0a];` sends two bytes for a `u16`.
  `u8` and `bool` are one byte and need no order.
- **The other way,** bytes become a number by conversion too:
  `$len = $hdr[2..4] as be u16;` reads two bytes as a big-endian `u16`.
  A byte string of the wrong length for the type is an error when the
  script is parsed, if its length is known then, and when it runs
  otherwise.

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
- A slice's length must be known when the script is parsed, so its
  bounds are literals, or expressions of literals and variables given to
  the parser; a slice of a run-time length is written with a fixed
  longest length, as `$buf[0..$n; 64]`. That spelling is a proposal, and
  open below.

## Where expressions can appear

| Place | What it takes |
|---|---|
| `$x = ...;`, `$x: T = ...;` | any expression; joined pieces if untyped |
| `send`, print commands | joined pieces, each an expression |
| `if`, `else if` | a `bool` expression |
| a call's arguments | expressions, joined pieces for byte arguments |
| `break value;` | any expression |
| `within`, `max`, `sleep`, `{n,m}` in patterns | a constant expression: literals, and variables given to the parser |

Constant expressions are worked out when the script is parsed, so
`max $limit * 2` is fine when `$limit` comes from `--var`, and keeps
memory fixed.

Patterns don't take expressions: a name in a pattern still matches the
bytes it holds, or the pattern it holds. Matching a computed value means
computing it first: `$want = $seq as be; expect $want;`.

## Memory

Every built-in type has a fixed size, an XTCE type's size is known from
its encoding or bounded by its length field, and every array has a
fixed length, so each name's room is known when the script is parsed,
as [allocation.md](allocation.md) needs. Expressions are worked out
into room made before the run: a value too big for its type is an
overflow error, never a bigger buffer.

## Grammar sketch

```
assignment ::= name [ ":" type ] "=" source ";"
type       ::= builtin-type | path | "[" type ";" number "]"
path       ::= [ "/" ] word ( "/" word )*
expr       ::= expr binop expr | unop expr | expr "as" type-or-order
             | expr "[" expr [ ".." [ "=" ] expr ] "]" | expr "." word
             | "(" expr ")" | literal | name | xtce-name | byte-string
             | text-string | "[" [ expr ( "," expr )* ] "]"
pieces     ::= expr+
```

`type-or-order` is a type, `be` or `le`, or `be T` or `le T` for bytes
to a number.

## Open questions

1. **Byte order for built-in numbers.** The proposal above is
   `$n as be` and `bytes as be u16`. Alternatives: types that carry
   their order, as `u16be` and `u16le`, which read shorter in a
   protocol definition; or Rust's own `$n.to_be_bytes()`, which would
   bring in method calls.
2. **Calls in expressions.** Functions are called only by a `call`
   statement today, by an earlier decision. Operators, `as` and indexing
   cover the needs above without calls; making `call` an expression, as
   in `$c = call crc16_ibm_3740($x, be) ^ 0xffff;`, could come later.
3. **The literal type.** An integer literal alone is an `i64` here; Rust
   uses `i32`. `i64` seemed the better default for protocol fields.
4. **Run-time slice lengths.** `$buf[0..$n; 64]` spells a slice whose
   length is known only when it runs, with its longest length. It is
   new syntax, with no Rust counterpart.
5. **Assignment operators.** `$seq += 1;` would be Rust-like, but each
   assignment binds a name anew, so `+=` would be the only assignment
   that changes a binding in place. Left out for now.
6. **Calibrations.** XTCE calibrations turn raw values into engineering
   units. Whether `as` applies them, or a separate keyword (`raw`, as
   [xtce.md](xtce.md) proposes) chooses raw values, is for the XTCE
   work.
