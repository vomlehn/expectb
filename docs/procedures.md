# Design: procedures in scripts

Status: implemented, as expectb(1) describes, but for the builders for
programs, `eb_fn` and `eb_return`, which wait for the statement
builders of [bindings.md](bindings.html). The decisions made in review are
under [Settled in review](#settled-in-review), and the ways the
implementation differs from this design under
[How it was built](#how-it-was-built).

An expect(1) script is Tcl, so it names a group of commands with `proc`
and runs it from several places, and a procedure can itself `expect`
and `send`. expectb has no way to do that: the functions a program gives
compute a value, and can't run statements. This is item 3 of
[parity.md](parity.html#what-could-come-next), and the first open question
of [bindings.md](bindings.html#open-questions).

This design adds procedures written in the script, and a parser
constraint, `--recursion`, which checks, when the script is parsed, that
no procedure calls itself, directly or through others.

## Goals

1. **Parity with `proc`:** a named block of statements, with
   parameters, that can `expect`, `send` and do anything else a script
   does, and can return a value.
2. **Simple things simple:** a script without procedures doesn't
   change, and a procedure is declared and called the way the rest of
   the language already reads.
3. **Rust-like syntax,** where it doesn't fight the language as it is.
4. **Memory fixed before the run,** as [allocation.md](allocation.html)
   needs: a script without recursion needs no stack of frames, and runs
   under `--mem-alloc=parsing-only`.
5. **A check that no recursion is used,** on by default, which a
   person running a script, or a program compiling one, can relax. A
   flag may relax a check only because the check's error says exactly
   where the problem is and which flag allows it, which is why
   `--overrides`, which changed what names meant far from the script,
   was removed while this was reviewed.

## Declaring and calling

```
fn login($user, $pass) {
    expect "login: ";
    send $user 0x[0d];
    expect "Password: ";
    send $pass 0x[0d];
}

fn reply($want: bytes) -> bytes {
    $r = expect within (5) .*? 0x[0d 0a];
    if $r == timeout {
        return 0x[];
    }
    return $r;
}

call login("operator", $pw);
$line = call reply("OK");
```

- **`fn` declares one,** as in Rust: `fn name(parameters) { ... }`, with
  `-> type` after the parameters when it returns a value. Tcl's `proc`
  was the other choice; `fn` follows the [Rust-like
  syntax](expressions.html#goals) the language already uses for types and
  operators.
- **The name is a bare word,** like a CRC a script declares with `crc`
  and like the program's functions, since it names a function, not a
  value; names with `$` stay for values. It may not be the name of a
  built-in function, a program's function, a CRC, or another procedure:
  that is a syntax error, so a call never has two meanings.
- **It is called with `call`,** as every function is: `call
  login(...);` runs it and drops its result, and `$x = call reply(...);`
  keeps it. A call is an expression, so `call f($a) + 1` works when `f`
  returns a number. To the person calling it, a procedure and a
  program's function look the same, as a Tcl `proc` and a built-in
  command do.
- **Declared at the top level of the script only,** not inside a block,
  a `loop` or another procedure. A procedure may be called before its
  declaration, as a Rust function may: the parser reads every
  declaration before resolving any call. Declaring one inside a block
  could come later, if a use turns up.
- **A parameter is a name,** with an optional type, as an assignment
  has: `$count: u16be`, or `$data`, untyped. A typed parameter gives
  each argument its type, as `$x: T = ...;` does, and an XTCE parameter
  type checks it, as
  [expressions.md](expressions.html#implementation) describes for names.
  An untyped one takes the argument's value and type as they are, as an
  untyped assignment does.
- **Arguments are values,** as a function's are: pieces joined, an
  expression, or a name. Each is worked out, left to right, and copied
  into the parameter before the body runs. There are as many arguments
  as parameters; a wrong number is a syntax error. Tcl's default values
  and `args` are left for later.

## What a body can see

- **Its parameters, the names it binds, and the variables given to the
  script,** with `--var` or by a program, which sit in a block around
  the script. It can't see the names the script binds at its top level,
  or the caller's names: Tcl's procedures don't see the caller's
  variables either, without `upvar` or `global`, and Rust's functions
  don't see the caller's locals.
- **A procedure changes the caller's names only by returning a value.**
  There is no `upvar` or `global`. Several values come back as an array,
  or as an XTCE aggregate once names hold those.
- **Settings are the run's,** not the procedure's: `config timeout = 5;`
  inside a procedure changes the timeout for the rest of the run. This
  differs from expect(1), where `set timeout 5` in a procedure sets a
  local variable that only that procedure's `expect`s see; expectb keeps
  settings in `config`, out of the variable name space (see
  [design.md](design.html)), so there is no local copy to set. To give
  one `expect` its own timeout, which is what a local `timeout` is
  mostly for, use `within`.
- **`expect_before` and `expect_after` in effect at the call** stay in
  effect in the body, as they do in expect(1), and one set in the body
  stays after it returns.
- **The I/O object is the run's,** as for every other command.

## Returning

- **`return value;`** ends the procedure and gives the value; `return;`
  ends one that returns nothing. Falling off the end of the body is a
  `return;`.
- **With `-> type`,** each returned value is given the type, as a typed
  assignment gives it. Without one, a procedure that returns a value
  gives it as it is, and every `return` in it must then give one.
- **A value keeps its kind:** a procedure may return what an `expect`
  gave, so a caller can test `if $r == timeout`.
- **Using the result of one that returns nothing,** as `$x = call
  login(...);`, is a syntax error.
- **`return` outside a procedure is a syntax error;** `exit` ends the
  run, as it does now.
- **`break` and `expect continue` don't cross a procedure.** A `break`
  in a body ends a `loop` in that body, and one with no `loop` around it
  in the body is a syntax error, even if the call is inside a `loop`.
  `return` inside a `loop`, a `match` clause or an `if` in the body ends
  the procedure.
- **`exit`** in a body ends the run, and `on_exit` runs, as it does now.

## Memory

Today the resolver gives every binding in the script a slot of its own,
sized for the longest value it can hold, and `Expectb::new` makes each
slot's room before the run. Procedures fit that with no new kind of
memory, as long as they don't recurse:

- **A procedure's parameters, the names its body binds, and its result
  each get slots,** once, as a block's names do, not one set for each
  call. A call copies its arguments into the parameter slots, runs the
  body, and copies the result into the caller's name. This is how
  FORTRAN 77 and other languages without recursion work, and needs no
  stack.
- **Sizes come from every call.** A parameter's slot is sized for the
  longest argument any call gives it, and a call's result for the
  longest any `return` gives. The resolver already works sizes out over
  passes until they stop growing; a call adds edges to that, from
  arguments to parameters and from `return`s to the result. The
  resolver works through procedures in call order, callers before the
  procedures they call, so that each pass carries arguments all the way
  down, and the limit on passes counts passes in which a size grew, not
  procedures.
- **Matching room** for the `expect`s and `match`es in a body is counted
  once, as it is for those in a block. `expect_before` and
  `expect_after` already add room for the largest anywhere in the
  script, so a body run under any caller's is covered.
- **Nothing is allocated by a call,** so a script with procedures, and
  without recursion, runs under `--mem-alloc=parsing-only`.

### Why recursion is different

A procedure that calls itself, directly or through others, while a call
to it is still running, would copy its new arguments over the slots the
running call is using. So recursion needs a frame for each call in
progress: the procedure's slots saved at the call, and put back at
return. Each frame is a fixed size, since the slots are, but how many
there are at once depends on what the script receives, so the memory a
recursive script needs isn't known when it is parsed.

With recursion allowed, by `--recursion=allow` or `warn`:

- **A call of a procedure in a cycle saves its slots in a frame,**
  allocated when the call is made, and freed when it returns. A call of
  a procedure in no cycle saves nothing, so a script that has some
  recursion pays for it only where it is.
- **`--mem-alloc=parsing-only` refuses a recursive script,** naming the
  cycle, as it refuses one with `max unbounded`:

  ```
  expectb: --mem-alloc=parsing-only can't be kept: these would allocate
  while the script runs: the call of retry at line 14, which recurses
  ```

- **Calls nest at most 1000 deep,** Tcl's default `interp
  recursionlimit`; a call past that fails, as a failed `expect` does,
  with an error naming the procedure and its line. This is needed
  anyway: expectb runs a body by recursion in Rust, and a script that
  recursed without end would otherwise overflow the process's stack.
  The limit applies to every call, so a script without recursion, whose
  calls nest no deeper than the number of its procedures, never meets
  it.

## The `--recursion` constraint

What the parser does when one procedure calls itself, directly or
through others:

```
--recursion=error    it is a syntax error, so the script doesn't run
                     (the default)
--recursion=warn     it is allowed, with a warning on standard error
--recursion=allow    recursion is allowed
```

- **The default is the restrictive one.** A script that needs
  recursion is refused with a message naming the flag that allows it,
  so the person running it finds out at once what to change. With
  recursion allowed by default, a person who meant to rule it out, and
  whose script recursed anyway, would never be told. expectb is meant
  for environments where memory is short, which expect(1) is not, so
  memory that can't be known before the run is something to ask for,
  not something to get by default. This differs from expect(1), whose
  procedures can always recurse.

- **The check is exact.** The resolver builds the call graph, a node for
  each procedure and an edge for each `call` of one in its body, and
  finds its cycles, with Tarjan's algorithm for strongly connected
  components: a procedure is recursive when its component has more than
  one procedure in it, or when it calls itself. A script can't call a
  procedure any other way: there are no function values, a pattern
  can't call, and a program's functions can't run statements, so no
  call is hidden from the parser, and the check never refuses a script
  that doesn't recurse.
- **Every cycle is reported, once, with its calls and their lines,**
  shortest first, so the message shows where to break it:

  ```
  expectb: line 9: recursion: retry calls login at line 9, which calls
  retry at line 4; give --recursion=allow to allow it
  expectb: line 21: recursion: walk calls itself at line 21; give
  --recursion=allow to allow it
  ```

  The library's message names `CompileOptions::recursion` instead of
  the flag, and the C and Python interfaces name their own options.
  With `warn`, the same lines, without the advice, are warnings, and the
  script runs.
- **A call that is never reached still counts,** such as one in an `if
  false { ... }`: the check is on the script's text, not on what the run
  does, as every syntax error is.
- **`-n`** reports it, as it reports the other syntax errors.
- **In the library,** `CompileOptions` gains `recursion: Recursion`:

  ```rust
  /// What to do when a procedure calls itself, directly or through
  /// others.
  pub enum Recursion {
      /// Make it an error, so the script doesn't compile: the default
      #[default]
      Error,
      /// Allow it, with a warning
      Warn,
      /// Allow it, saving the procedure's names at each call
      Allow,
  }
  ```

  The C and C++ interface has `eb_options.recursion`, with
  `EB_RECURSION_ALLOW`, `EB_RECURSION_WARN` and `EB_RECURSION_ERROR`,
  and Python `Script(text, recursion="error")`.
- **With `--mem-alloc=parsing-only`,** a recursive script is refused
  under every setting: by the parser under `error`, the default, and by
  `Expectb::new` under `warn` and `allow`, as the allocation check
  refuses one with `max unbounded`.

## Building procedures from a program

The [bindings](bindings.html#the-model) build a script from statements.
Procedures add two builders: `eb_fn(name, parameters, body)`, which
declares one in the list it is added to, at its top level, and
`eb_return(value)`. A program calls one with `eb_call`, as it calls any
function, and the recursion check runs when the list is compiled, as the
other syntax checks do.

## Lexing and grammar

- **New keywords:** `fn` and `return`. A script that uses either as a
  bare word, as a `call` argument, would have to change; none of the
  words a call takes today, such as `be` and `le`, is one.
- **A new token,** `->`. `-` followed by `>` has no meaning today, so
  nothing clashes.
- **Grammar sketch:**

  ```
  fn-decl   ::= "fn" word "(" [ param ( "," param )* ] ")"
                [ "->" type ] "{" commands "}"
  param     ::= name [ ":" type ]
  return    ::= "return" [ pieces ] ";"
  ```

  `fn-decl` is allowed only among the script's top-level commands;
  `return` anywhere a command is, and checked by the resolver to be in a
  body.

## Implementation

| File | What changes |
|---|---|
| `libexpectb/src/lexer.rs` | the `fn` and `return` keywords and the `->` token |
| `libexpectb/src/parser.lalrpop` | `FnDecl`, allowed only at the top level, and `ReturnCmd` |
| `libexpectb/src/cmd.rs` | `FnDecl`, holding its parameters and its body in an `Rc<Cmds>`; `Return`; a call of a procedure, which copies the arguments into the parameter slots, runs the body, and stops it at a `return`, as `break` stops a `loop`; saving and restoring frames for a procedure in a cycle; the depth limit |
| `libexpectb/src/resolve.rs` | the table of procedures, read before any call is resolved; `FunctionRef::Proc`; the call graph and its cycles; the `Recursion` setting, its errors and warnings; sizing parameters and results from the calls; a note for `--mem-alloc=parsing-only` for each recursive call |
| `libexpectb/src/parse.rs` | `CompileOptions::recursion` |
| `libexpectb/src/lib.rs` | the error for calls nested too deep |
| `libexpectb/capi`, `libexpectb/python` | `recursion` in the options, `eb_fn` and `eb_return` |
| `expectb-cmd/src/main.rs` | `--recursion` |
| `expectb-cmd/docs/expectb.1` | procedures, `return`, `--recursion`, and the regenerated syntax |
| `libexpectb/docs/libexpectb.3` | `Recursion` and the new builders |
| `docs/parity.md` | `proc` marked **Yes**, and the list of what could come next |
| `examples/` | a login procedure called for two users, and a recursive one refused by `--recursion=error` |

Tests: a call with and without a result; typed and untyped parameters,
and an XTCE-typed one; `return` from inside a `loop` and a `match`;
`break` refused across a call; a body that can't see the top level's
names but sees `--var`'s; sizes worked out from several calls; a script
with procedures running under `--mem-alloc=parsing-only`; direct,
mutual and three-way recursion under `allow`, `warn` and `error`, with
the messages; recursion refused by `parsing-only` under `allow`; the
depth limit; and a call before the declaration.

## How it was built

- **Parameters are assignments.** A call stores each argument in a
  hidden slot of the procedure's, and the body begins with an assignment
  of each to its parameter, `$p: T = <argument>;`, so a parameter's
  type, built in or XTCE, is given and checked exactly as an
  assignment's is. An argument is given its parameter's built-in type
  as it is stored, so `call f(21)` gives 21 to a `u16be`, and checked
  against it at the call, so a wrong one is reported at the call's line.
- **A procedure lives in `libexpectb/src/procs.rs`:** `FnDecl`, which a
  call finds among the script's top-level commands by the procedure's
  index, and `Return`, which unwinds to the call as an error variant,
  `ExpectbExecutorError::Return`, as `exit` unwinds to the run.
- **`-> type` takes a built-in type.** An XTCE type after `->` isn't
  read yet; a parameter may have one.
- **A result that grows with an argument, passed back to the same
  procedure,** as `$a = call twice($a);` where `twice` joins its
  argument to itself, has no limit: a parameter's room is shared by
  every call, and each pass of the resolver widens it again, so the
  script is refused under `--mem-alloc=parsing-only`. Fixed-size values,
  such as a counter passed back as `$seq = call next($seq);`, don't grow.
- **The depth limit also watches the stack.** Calls nest at most 1000
  deep, but a script may now run on any thread, and a debug build takes
  several kilobytes of stack for each call, so a call also fails when
  less than 128K of its thread's stack would be left, found on Linux
  with `pthread_getattr_np`, in `libexpectb/src/stack.rs`. A deep call
  then fails as a failed `expect` does, rather than overflowing the
  stack, which aborts the process. The check is on by default, as the
  more restrictive choice; `--stack-check=false`, `RunOptions::
  stack_check` false, or `stack_check` in C and Python leaves it out,
  and its cost, measuring the stack at each call, for a program that
  knows its thread's stack is big enough. The two limits fail with
  different errors, so each says which was reached: `TooDeep` for 1000
  calls, and `StackShort`, which names the option, for the stack.
- **The message for recursion** names the flag, in the library too:
  `recursion: f calls itself at line 3; allow it with
  --recursion=allow`. C has `EB_RECURSION_ERROR` (0, so options left at
  zero are the restrictive ones), `EB_RECURSION_WARN` and
  `EB_RECURSION_ALLOW` in `eb_parse_options.recursion`, and Python
  `Script(text, recursion="error")`.
- **Under `--mem-alloc=parsing-only`,** a recursive procedure is named
  as `the procedure f at line 3`.
- **No example yet:** the tests in expectb-cmd and libexpectb's XTCE codec cover
  what the planned example would have shown.

## Settled in review

1. **`--recursion` defaults to `error`.** The general rule is that the
   more restrictive setting is the default: someone who needs the other
   is told so by an error naming the flag, while someone who relied on
   a permissive default to catch a mistake would hear nothing. expectb
   is meant for memory-constrained environments, which expect(1) isn't.
2. **The keyword is `fn`,** as Rust's, not Tcl's `proc`, following the
   Rust-like syntax of the rest of the language.
3. **Settings are the run's,** and a procedure's `config` changes last
   after it returns. `within` gives one `expect` its own timeout, which
   is what a local `timeout` is mostly for in expect(1); a form that
   sets a setting for a block can come later, if a use turns up.
4. **No default values, and no variable number of arguments,** for now:
   a call gives exactly as many arguments as there are parameters.
   Defaults, as `$b: u8 = 2`, can be added later without breaking a
   script; Tcl's `args` fits expectb least, as its arrays hold only
   numbers and have a fixed length.
5. **No `global`:** a body sees its parameters, its own names and the
   variables given to the script, and changes the caller's names only
   by returning a value, as a Rust function does. A procedure's effect
   on the script is then plain at each call, as in
   `$seq = call next($seq);`.
