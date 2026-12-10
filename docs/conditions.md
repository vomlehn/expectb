# Design: conditions and functions

Status: implemented, as expectb(1) describes, apart from the details
expectb(1) notes where the implementation differs.

This builds on the designs for [matching](matching.html) and for
[captures and names](captures.html). How conditions and functions work, as
a script writer needs to know it, will be described in the expectb(1)
man page once they are implemented.

## Goals

1. Let a script act on what it received after an `expect` or a
   `match`: whether anything matched, why not if nothing did, and
   whether a value is the one expected.
2. Compute values a protocol needs, starting with CRCs, without
   building each algorithm into a command of its own.
3. Let a program give a script functions of its own, which it calls the
   same way as the built-in ones.
4. Print a value as text when it is text, such as a user name or a
   header, without deciding yet how printing will be formatted.
5. Keep simple things simple: one form of `if`, one way to compare, and
   presets for the CRCs people actually use.
6. Preclude nothing XTCE needs. The CRC model is the one XTCE uses, so
   that `pack` and `unpack` can share it later.

## Conditions

```
if $reply == timeout {
    println "no reply";
} else if $reply == nomatch {
    println "unexpected reply";
} else if $reply == "OK" 0x[0d 0a] {
    println "ok";
} else {
    send $reply;
}
```

- **The form is Rust's.** `if condition { commands }`, then any number
  of `else if condition { commands }`, then an optional
  `else { commands }`. As in Rust, the braces are always needed, and
  there are no parentheses around the condition.
- **An `if` may expect instead.** `if expect pattern { commands }` is
  the short form of a `match`: each `else if expect` that follows it
  directly is another try of it, against the same input, and its `else`
  runs on anything else; without an `else`, the script carries on after
  a timeout or the end of the input, as expect(1) does. An `if` that
  tests a condition may `else if expect`, and an `if expect` may `else`
  into an `if` that tests a condition; an `else if expect` after a
  condition is a new match, which waits for new input. See expectb(1).
- **A condition is one comparison.** It is `value == value` or
  `value != value`, nothing else. Nested `if`s cover "and" and "or" for
  now. `&&`, `||` and `!` are reserved for later and aren't valid
  today.
- **A value is one or more pieces, joined,** exactly as in `send`. A
  piece is a hex string, a text string, a name or a function call. So
  `$reply == "OK" 0x[0d 0a]` compares `$reply` with the four bytes
  `4f 4b 0d 0a`.
- **Comparison is exact.** Two values are equal if they have the same
  length and the same bytes. There are no masks, ranges or other pattern
  operators in a comparison: testing a value against patterns is what
  `match $value { ... }` is for. Keeping the two apart means "equal"
  always means equal.
- **The kind of a value is tested with its word.** An assigned
  `expect` or `match` gives a value of kind `nomatch`, `timeout` or
  `eof` when nothing matched (see
  [captures.md](captures.html#the-value-of-an-expect-or-a-match)), so
  `if $reply == nomatch { ... }` asks whether nothing matched, and
  `== timeout` and `== eof` ask why the input stopped. Such a value
  equals only its own word, whatever its bytes, and is never equal to
  bytes, so each test is unambiguous. The bytes that came with it are
  given by `call received($reply)`, described below.
- **Emptiness is `== 0x[]`.** `0x[]` is the empty hex string, so
  `if $x == 0x[] { ... }` asks whether `$x` is empty. No `empty` or
  `notempty` word is needed.
- **Scope.** Each block of an `if` is a block like any other: a name
  bound inside it lives until the block ends.
- **Ordering is not defined.** There is no `<` or `>` on values: on
  bytes it could only mean comparing them in lexical order, which is
  rarely what a protocol means. Ordering waits for XTCE, whose
  parameters have types with numeric values. The characters stay
  reserved.

### Lexing

- `==` and `!=` are new tokens. A lone `=` is the assignment of the
  captures design, and a lone `!` is reserved.
- `if` and `else` are new keywords. `nomatch`, `timeout` and `eof`,
  which can be compared with, are keywords from the captures design.
- A condition is followed by `{`, which already can't be confused with
  a repetition count. Values contain no pattern operators, so nothing in
  a condition clashes with pattern syntax.

## Functions

A function computes a value from its arguments. It is called with the
`call` statement:

```
$check = call crc16_ibm_3740([02] $body 0x[03], be);
send 0x[02] $body 0x[03] $check;

$crc = expect .{2};
$want = call crc32_iso_hdlc($frame, le);
if $crc != $want {
    eprintln "bad CRC";
    exit failure;
}

call log_event("login");       # a call whose result isn't needed
```

- **A call is a statement.** `call name(argument, ...);` calls a
  function, and `$x = call name(argument, ...);` keeps its result, the
  way `$x = expect ...;` keeps a match. A call can't go in the middle of
  a value, a condition or a pattern; its result is used through the name
  it is bound to. So every value in a script is a name or a literal,
  and everything that computes or does something is a statement:
  `expect`, `match`, `expect_tty`, `env`, `config`, `pack`, `unpack` and
  `call`.
- **The function's name** is a bare word after `call`, followed by its
  arguments in parentheses. Names always start with `$`, and the word
  always follows `call`, so a function's name can't be confused with a
  name or a keyword.
- **Arguments are always by position,** separated by commas. A value
  argument is one or more pieces, joined: hex strings, text strings and
  names. The CRC functions also take a word, `be` or `le`, for the byte
  order. There are no named arguments anywhere, so every call looks the
  same.
- **Built in, the program's or declared, and checked when parsed.** The
  functions are the ones in the table the program gives (see
  [Where functions come from](#where-functions-come-from)), which holds
  the built-in functions and any the program adds, and CRCs a script
  declares, described below. An unknown function, the wrong number of
  arguments, or an argument of the wrong kind is a parse error.
- **A function that fails** makes the `call` fail, and the script exit
  with a failure status, with the function's message and the line.
- **Memory.** A function's result has a size known when the script is
  parsed, so its storage is allocated with everything else, and
  computing it allocates nothing. That fits
  [allocation.md](allocation.html).

The cost is a line: a CRC can't be written in the middle of the `send`
that sends it, but is computed into a name first. In return, a value is
always something already computed, and the order things happen in is
the order of the statements.

This also covers the checksum idea that expectb(1) once listed as a
possible future enhancement. There is no need for markers around a span:
the span is simply the function's argument.

### Where functions come from

Every function a script calls is found in a table of functions, which
the program running the script gives to libexpectb. The table is how
functions are resolved: a name that isn't in it is an unknown function.

```rust
let mut signer = Signer::new(&key);            // the program's own state
let mut functions = Functions::builtin();      // crc presets, ...
functions.add(Function {
    name: "sign",
    args: &[Arg::Value],
    max_len: 32,
    call: Box::new(move |_ctx, args, out| signer.sign(args[0].bytes(), out)),
})?;

let cmds = compile(&script, mission.as_ref(), &functions)?;
let mut eb = Expectb::new(read_size, max_retries, timeout, verbose, io,
                          cmds, mission, functions);
```

- **An entry** gives the function's name, the kinds of its arguments
  (a value, or a word such as `be` and `le`), the longest result it can
  give, and the function.
- **The function is a closure,** so it can keep state of its own, such
  as a key, a counter or a connection to something else in the program:
  a `Box<dyn FnMut(&Context, &[Arg], &mut [u8]) -> Result<usize,
  FunctionError> + 'a>`. `'a` is the lifetime of what it borrows, as for
  callbacks in [bindings.md](bindings.html); a closure that owns its state
  is `'static`. A script runs on one thread, so the closure needn't be
  `Send`.
- **It writes its result into the buffer it is given,** which is as long
  as the entry's longest result, and returns how many bytes it wrote.
  So a call allocates nothing, as allocation.md requires, unless the
  closure itself allocates. The `Context` gives it what built-in
  functions need from the running script, such as the mission, for
  `xtce_digest()`.
- **The table is given twice:** to the parser, which checks every call
  against its entry -- an unknown name, the wrong number of arguments,
  an argument of the wrong kind -- and sizes the storage for its result;
  and to `Expectb::new`, which calls the functions while the script
  runs. `Expectb::new` checks that it was given the table the script
  was compiled with, as it does for the mission.
- **The built-in functions are entries too.** `Functions::builtin()`
  gives a table with every built-in function: the CRC presets,
  `received` and, with XTCE, `xtce_digest`. A program adds its own to
  it.
- **Functions can't be replaced.** Adding a function whose name is
  already in the table, built in or added, or is a keyword, is an error
  from `add`, and there is no way to remove an entry. So a built-in
  function always does what the documentation says, whatever program
  runs the script. A CRC a script declares can't take a name in the
  table either, as before.
- **`text()` isn't in the table.** It says how to print a value rather
  than computing one, so it is part of the `print` statements, not a
  function, and isn't called with `call`.
- **expectb's command line** uses `Functions::builtin()`. A program
  that embeds libexpectb is how functions of its own get in.
- **Other languages.** The C interface takes the same table, as an
  array of entries, each a C function pointer and a `void *` for its
  state, which is C's form of a closure, with a function to free the
  state when the table is dropped. C++ takes any callable, and Python
  any callable object, both of which can hold state.

XTCE missions can need functions too: transform and custom algorithms
are supplied by the program, and the run-time codec takes them as
functions registered with the mission. Those are the codec's, with
signatures XTCE defines, so they are given to tcs-xtce, not put in
this table.

### Printing a value as text

For now a value prints as hex bytes, as `0x[61 6c 69 63 65]`, as
[captures.md](captures.html#printing) describes. That is right for binary
data, but a user name, a host name or an HTTP header is text, and should
print as text. `text()` says to print a value that way:

```
println "logged in as " text($user);  # logged in as alice
$status = expect "HTTP/1.1 " .{3} .{0,64}? 0x[0d 0a];
eprintln "got: " text($status);       # got: HTTP/1.1 404 Not Found
```

- **It only says how to print.** `text($x)` is allowed only among the
  things printed by `print`, `println`, `eprint` and `eprintln`, and in
  the prompts of `expect_tty` and `expect_tty_secret` (see
  [script-options.md](script-options.html#asking-the-user)). Anywhere
  else, such as in `send`, a pattern, a condition or an assignment, it
  is a parse error. Those places already use a value's bytes exactly as
  they are, so `text()` would mean nothing there. It isn't a function:
  it isn't in the table, and isn't called with `call`.
- **Its argument is a value,** one or more pieces joined:
  `text($user "@" $host)`.
- **The bytes are printed as they are,** as expect(1) prints with
  `send_user` and `puts`: every byte is written unchanged, carriage
  returns and line feeds included, so a reply of several lines prints as
  several lines, and bytes that aren't UTF-8 are written as they are.
  Nothing is escaped. So, as in expect(1), bytes received from the other
  end can include control characters that the terminal acts on; to see
  every byte, print the value without `text()`, in hex.
- **Memory.** Printing writes the bytes straight out, so it needs no
  buffer and allocates nothing.

`text()` decides nothing about the richer formatting planned for later,
in the style of Rust's `print!()` or C's `printf()`. Either can take it
in: with Rust's style, `text()` would sit beside a `{}` that formats a
value, and with C's, it would be a `%s`. Until then,
it is the one way to print a value as anything but hex.

### The bytes that came

When nothing matched, the bytes that came still matter: they are what
to print in an error message, or what to look at to find out why. A
value of kind `nomatch`, `timeout` or `eof` keeps them, and the
built-in function `received` gives them:

```
$reply = expect "OK" 0x[0d 0a];
if $reply == eof {
    $got = call received($reply);
    eprintln "connection to host failed: " text($got);
    exit failure;
}
```

This is expect(1)'s `$expect_out(buffer)` in its `eof` pattern.

- **The value** is the bytes that go with its argument, as a value of
  kind bytes, so it can be sent, compared or printed like any other.
  For `nomatch`, `timeout` and `eof`, those are the bytes looked at
  before the command ended. For a value that is already of kind bytes,
  it is that value.
- **Its argument** is a value: usually one name, but pieces can be
  joined as for any function.
- **It is an ordinary function,** called with `call` like any other.
- **Memory.** Its result is no longer than its argument's bytes, whose
  storage is already allocated, so it needs nothing more.

### The host at the other end

The host the script is talking to, which expect(1) scripts keep in a
variable such as `$host`, is one of the values `config` gives, as
`$host = config peer_host;`: see
[script-options.md](script-options.html#config).

### Numbers

CRC declarations are the only place numbers appear outside `sleep`:

- decimal, such as `16`, or hexadecimal with `0x`, such as `0x1021`;
- whole numbers only, with no sign;
- a number too big for its parameter is a parse error;
- `0x1021` is lexed as one token. Today the lexer would read it as the
  number `0` followed by an unknown word, so this is a small lexer
  change.

A hex string such as `0x[10 21]` is bytes, not a number, and stays so.
Numbers aren't values: they can't be sent or compared.

## CRCs

### The model

CRCs are described with the parameters XTCE uses: those of the
Rocksoft model, which most CRC catalogues also use. One extra
parameter, `order`, gives the byte order of the result, as you asked.

| Parameter | Rocksoft name | Meaning |
|---|---|---|
| `width` | width | the CRC's size in bits, from 1 to 128 |
| `polynomial` | poly | the generator polynomial, without its top bit |
| `init` | init | the register's starting value |
| `reflect_data` | refin | true if each input byte is taken low bit first |
| `reflect_remainder` | refout | true if the result is bit-reversed before the final XOR |
| `final_xor` | xorout | XORed with the result |
| `order` | (none) | `be` or `le`: the order of the result's bytes, given at each call |

Table: The CRC model's parameters

The parameter names follow XTCE's CRC description. They will be
checked against the XTCE schema when the XTCE work starts, so that a
CRC in a script and a CRC in an XTCE file are the same thing, and
`pack` and `unpack` can share the code.

**The result** is a value of `(width + 7) / 8` bytes, in the given
order. A width that isn't a multiple of 8, such as a CRC-5 or a CRC-15,
is right-aligned: the CRC is in the low bits and the spare high bits
are zero. Placing such a CRC at a bit position within a field is
`pack`'s job, when XTCE comes.

**`order` has no default.** `be` puts the most significant byte first,
and `le` the least. A script must always say which. This is the one
byte-order decision made before the XTCE work, and only for CRC
results.

### Declaring a CRC

When no preset fits, a script declares the CRC once, with every
parameter named, and then calls it exactly as it would a preset:

```
crc my_crc {
    width 16;
    polynomial 0x1021;
    init 0xffff;
    reflect_data false;
    reflect_remainder false;
    final_xor 0;
}

$check = call my_crc([02] $body, be);
send 0x[02] $body $check;
```

- **Every call is positional.** A declared CRC takes the value and then
  the byte order, like a preset, so nothing marks it out at the place
  it is used.
- **The parameters are named in the declaration.** Each is written once,
  by name, in any order, ending in `;`. So `init` and `final_xor` can't
  be swapped by mistake, and a missing or repeated parameter is
  reported by name.
- **Every parameter must be given.** There are no defaults, because a
  CRC with one parameter quietly wrong is the hardest kind of bug to
  find. `true` and `false` are words that only mean something here.
- **The byte order isn't part of the declaration.** It says where the
  result's bytes go, not how the CRC is computed, so it is given at
  each call. XTCE separates the two the same way: the CRC algorithm in
  one place, the field's encoding in another.
- **The declaration matches XTCE's,** where a CRC is described once, in
  the encoding description, not at each use. The table for it is also
  made once.
- **Scope.** A declaration can go wherever a command can. Its name can
  be used from there to the end of the block it is in, like a name
  bound by `$name =`.
- **No clashes with built-ins.** Declaring a CRC with the name of a
  preset, or of any other built-in function, is a parse error. So
  built-ins need no marking, and a name such as `crc32_iso_hdlc` always
  means the same thing.
- **The pattern for later.** If scripts are ever able to define other
  functions, a declaration like this is the form they would take.
- **Lexing.** `crc`, `true` and `false` become keywords. A declared
  CRC's name is a bare word, like the name of any other function.

### Presets

Most protocols use a well-known CRC, so the common case is a preset
that takes the value and the byte order:

```
$check = call crc16_ibm_3740($frame, be);
```

**The whole catalogue is provided.** The presets are the 113 entries of
the CRC catalogue kept by Greg Cook's reveng project, from 3 to 82 bits
wide. Each is named after its catalogue entry: `CRC-16/IBM-3740` becomes
`crc16_ibm_3740`, lowercased, with `/` and `-` turned into `_`. The
catalogue gives each CRC one unambiguous name, and names such as
"CRC-16/CCITT", which several different CRCs go by, are avoided on
purpose.

The data comes from the `tcscrc` crate, CRC software written in Rust
with C/C++ and Python bridges, whose table is generated from the reveng
catalogue and which is licensed, like expectb, under MIT or Apache-2.0.
So the presets can't drift from the catalogue or from the CRCs
tcspecial's framing nodes name, and updating the crate updates them.

**The commonly used presets are listed first.** The man page has them
in a table of their own, in a CRC PRESETS section, with the protocols
and formats that use each, because a script writer usually knows the
protocol and not the CRC's catalogue name. The whole catalogue follows,
sorted by width and then by name, with every parameter and check
value. That listing is made from the crate at build time, as the syntax
summary is made from the grammar, so it can't go out of date.

The commonly used presets proposed are these. They are chosen by
judgment, from where each CRC appears in widely used protocols, buses,
storage and file formats, not from any measure of use. They should
cover nearly all the CRCs people go looking for:

| Preset | Bits | Used by |
|---|---|---|
| `crc5_usb` | 5 | USB token packets |
| `crc7_mmc` | 7 | SD and MMC card commands |
| `crc8_smbus` | 8 | SMBus packet error checking; the plain "CRC-8" |
| `crc8_maxim_dow` | 8 | Dallas/Maxim 1-Wire |
| `crc8_sae_j1850` | 8 | SAE J1850 vehicle buses |
| `crc8_autosar` | 8 | AUTOSAR |
| `crc15_can` | 15 | CAN |
| `crc16_arc` | 16 | the plain "CRC-16"; ARC and LHA archives |
| `crc16_ibm_3740` | 16 | many embedded protocols; often called CRC-16/CCITT-FALSE |
| `crc16_ibm_sdlc` | 16 | HDLC, X.25, PPP and IrDA frame checks; also called CRC-16/X-25 |
| `crc16_kermit` | 16 | Kermit; often called CRC-16/CCITT |
| `crc16_xmodem` | 16 | XMODEM and ZMODEM |
| `crc16_modbus` | 16 | Modbus RTU |
| `crc16_usb` | 16 | USB data packets |
| `crc16_dnp` | 16 | DNP3 |
| `crc16_mcrf4xx` | 16 | Microchip RFID tags |
| `crc16_t10_dif` | 16 | SCSI T10 data integrity field |
| `crc17_can_fd` | 17 | CAN FD, short frames |
| `crc21_can_fd` | 21 | CAN FD, long frames |
| `crc24_ble` | 24 | Bluetooth Low Energy |
| `crc24_openpgp` | 24 | OpenPGP ASCII armour |
| `crc32_iso_hdlc` | 32 | Ethernet, PPP, zip, gzip and PNG; the plain "CRC-32" |
| `crc32_iscsi` | 32 | CRC-32C: iSCSI, SCTP, ext4 and Btrfs |
| `crc32_bzip2` | 32 | bzip2 and ATM AAL5 |
| `crc32_mpeg_2` | 32 | MPEG-2 transport streams |
| `crc32_cksum` | 32 | POSIX `cksum` |
| `crc32_autosar` | 32 | AUTOSAR |
| `crc32_jamcrc` | 32 | CRC-32 without its final XOR |
| `crc64_ecma_182` | 64 | ECMA-182 |
| `crc64_go_iso` | 64 | ISO 3309 64-bit CRC |
| `crc64_nvme` | 64 | NVMe |
| `crc64_xz` | 64 | xz |

Table: The CRC presets

Every preset is tested against the catalogue's check value: its CRC of
the nine ASCII bytes `123456789`.

### Computing

Each distinct set of parameters gets a 256-entry table, made when the
script is parsed. A CRC is then a table lookup per byte, with no
allocation while the script runs. A table is 256 entries of up to
16 bytes, 4K at most, and is counted against `--max-match-memory`, or its
successor once [allocation.md](allocation.html) settles how memory is
reported.

## XTCE

- **CRCs.** The model and its parameter names are XTCE's, so an XTCE
  CRC field can be computed by the same code when `pack` fills it in and
  when `unpack` checks it. `match $value { ... }` would apply that check
  before a try wins, as the
  [XTCE notes](matching.html#two-levels-recognising-bytes-then-decoding-them)
  propose.
- **Comparisons.** `==` and `!=` compare raw bytes, which is what XTCE
  treats as primary. Comparing decoded or calibrated values, and
  ordering them with `<` and `>`, comes with XTCE's typed parameters,
  in [xtce.md](xtce.html#comparing).
- **Strings.** `text()` takes bytes as UTF-8, which is what expectb's
  text strings already are. XTCE string parameters carry their own
  encoding, such as UTF-16, so printing a decoded XTCE string will
  belong to XTCE's typed parameters, not to `text()`. Nothing here gets
  in its way.
- **Names.** Functions are bare words after `call`, and names always
  start with `$`, so neither takes anything from the namespace XTCE
  paths need.

## Settled in review

- Emptiness is tested with `== 0x[]`; there is no `empty` or `notempty`.
- CRCs follow XTCE's model, with an extra parameter for the result's
  byte order.
- `if` takes Rust's form, with `else if` and `else`.
- The whole reveng catalogue is provided as presets, with the commonly
  used ones listed first, with what uses them.
- A CRC with no preset is declared once, with named parameters, and
  called by position like a preset. Function calls never take named
  arguments.
- Functions are called only with the `call` statement, `call f(...);`
  or `$x = call f(...);`, never in the middle of a value. So a call
  can't be an atom in a pattern.
- Functions are resolved through a table the program gives, whose
  entries are closures that can keep state. A function in the table
  can't be replaced, built in or not.
- `text()` prints a value's bytes as they are, with nothing escaped, as
  expect(1) prints.
