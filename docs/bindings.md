# Design: using libexpectb from Rust, C, C++ and Python

Status: proposed, for review, and partly implemented. What is
implemented is described in libexpectb(3) and under
[Implemented so far](#implemented-so-far).

This document proposes how programs in Rust, C, C++ and Python use
libexpectb: they build a script from statements, give it functions of
their own, which the script calls with the `call` statement, and run it.
The library interface is described in libexpectb(3) once the design is
settled. It builds on the allocation design, in `allocation.md`, the
captures design, in `captures.md`, and the functions of
`conditions.md`.

## Goals

1. Let a program build a script from the statements of the language,
   one at a time or parsed from expectb text, and give it functions of
   its own, which the script calls wherever a statement can go.
2. Have the order the script runs in follow from how it is built, so
   that nothing can be run out of order.
3. Give Rust, C, C++ and Python the same vocabulary, as far as each
   language allows, in that order of priority.
4. Keep simple things simple: a function that only does something
   returns no bytes, and a script that is all expectb text is one call.

expect(1) is written in Tcl, so its scripts are Tcl and the program's
code is just a Tcl procedure, called by name. expectb has its own
language, so the program's code is a function in a table, which a script
calls by name with `call`, as an expect(1) script calls a procedure.

## The model

A script is a tree of statements, built by the program and then run:

- **Statements come from builders,** one for each statement of the
  language, named after it: `eb_send`, `eb_expect`, `eb_match`,
  `eb_loop` and so on. `eb_parse` parses expectb text into statements.
- **A list of statements** is what `eb_parse` returns, what a body
  holds, and what is run. Lists join, in order.
- **The program's code is functions,** in the table of functions that
  [conditions.md](conditions.html#where-functions-come-from) describes,
  given when the script is run. The script calls them with `call f(...);`
  or `$x = call f(...);`, which can go anywhere a statement can go,
  including inside a `try` or a `loop`. There are no callbacks besides.
- **The script handles flow.** Loops, branches, `break` and `exit` are
  written in the script, as in a script file. A function computes a
  value, or does something and returns no bytes; it doesn't change the
  flow. A function that fails ends the run with its error.
- **Running** sizes and allocates everything the script needs, then runs
  it to the end, or to an `exit` or an error.

The order is the tree. A program can't run a statement out of place,
because statements only run where the tree puts them.

## Rust

### An example

```rust
use libexpectb::{prelude::*, Expectb, Function, Functions, Io};

fn main() -> libexpectb::Result<()> {
    let mut lines = 0;

    let mut functions = Functions::builtin();
    functions.add(Function::new("sign", &[Arg::Value], 32,
        |_ctx, args, out| sign(args[0].bytes(), out)))?;
    functions.add(Function::new("log_line", &[Arg::Value], 0,
        |_ctx, args, _out| {
            lines += 1;
            log(args[0].bytes());
            Ok(0)
        }))?;

    let login = eb_parse(r#"
        expect "login: ";    send "admin\n";
        expect "Password: "; send "secret\n";
        expect "$ ";
    "#);

    let uptime = eb_send(r#""uptime\n""#)
        + eb_match([
            eb_try(r#""load average" .{0,40}? 0x[0a]"#, ()),
            eb_try(r#""not found""#,
                   eb_parse(r#"eprintln "no uptime"; exit failure;"#)),
        ]);

    // A function with a value: the script binds it to $token
    let auth = eb_parse(r#"
        $nonce = expect "nonce " .{16} 0x[0a];
        $token = call sign($nonce);
        send "auth " $token 0x[0a];
    "#);

    let watch = eb_send(r#""tail -f /var/log/app\n""#)
        + eb_loop(eb_match([
            eb_try(r#""READY""#, eb_break()),
            eb_try("$line = .{0,200}? 0x[0a]",
                   eb_parse("call log_line($line);")),
        ]));

    let script = login + uptime + auth + watch + eb_send(r#""exit\n""#);
    Expectb::new(functions).parsing_only()
        .run(script, Io::tcp("device:23"))?;

    println!("{lines} lines");
    Ok(())
}
```

### The builders

| Function | Builds |
|---|---|
| `eb_send(data)`, `eb_expect(pattern)` | `send data;`, `expect pattern;`, with `$name =` for a capture |
| `eb_match([...])` | `match { ... }`, from its arms |
| `eb_try(pattern, body)`, `eb_otherwise(body)` | a `try`, `try($name) pattern`, and an `otherwise`, which goes last |
| `eb_loop(body)`, `eb_break()`, `eb_exit(status)` | `loop`, `break;`, `exit` |
| `eb_print(text)`, `eb_println(text)`, `eb_sleep(secs)` | the printing commands and `sleep` |
| `eb_parse(text)` | any statements, parsed from expectb text, including `call` |
| `eb_stmts([...])` | a list of statements, from an array of them |

There is no builder for `call`: a call is written in expectb text, with
`eb_parse`, as in `eb_parse("call log_line($line);")`, so it reads the
same in a program as in a script file.

The prefix keeps the names of the statements without clashing with
Rust's keywords: `try`, `match` and `loop` are all reserved, and Rust
doesn't allow a macro to be named after a keyword either. The same
names serve C, C++ and Python, where `try` is a keyword too.

### The types

| Type | What it is |
|---|---|
| `Stmt<'a>` | one statement |
| `Stmts<'a>` | a list of statements, in order: from `eb_parse`, `eb_stmts` and `+` |
| `Arm<'a>` | a `try` or an `otherwise`; only `eb_match` takes one |

- **`+` joins** any mix of `Stmt` and `Stmts`, in order. A body or a
  script can be anything that converts into `Stmts`: a `Stmts`, one
  `Stmt`, or `()` for an empty body.
- **A list isn't a block.** Joining lists doesn't make a new scope, so a
  `$nonce` bound in one piece is seen by the next, as for statements in
  one block in `captures.md`.
- **`Arm` is a type of its own,** so the compiler rejects a `try` where
  a statement goes. The types follow the grammar.

### Functions can borrow

`'a` is the lifetime of whatever the functions in the table borrow. In
the example, `log_line` borrows `lines`, which the program reads after
the run. `Expectb::new` takes the table, and `run` takes the `Expectb`,
so the borrow ends when `run` returns. A function that owns its state
has no borrows, and its table has the lifetime `'static`.

### Statements can be reused

A statement is shared, not copied: inside, it is an `Rc` of the built
node, so `clone` is cheap and doesn't copy the tree. A piece can go in
more than one place:

```rust
let script = login.clone() + work + eb_send(r#""logout\n""#) + login + more;
```

- **A statement can't change once built,** so sharing it is safe.
- **A function's own state can change.** It is a closure that is
  `FnMut`, held in the table, which the session owns.
- **A function can't run inside itself.** It is called by a `call`
  statement and returns before the next statement, and it can't run
  statements of its own, so nothing can call it again while it runs.
- **`Arc`, not `Rc`.** Everything should be thread-safe, so statements
  are shared with `Arc`. A compiled script is `Send` and `Sync`, and
  runs on several threads at once, each run with its own I/O object;
  commands, I/O objects and functions are `Send`, and commands `Sync`
  too. A run itself is `Send`, its XTCE included, since tcs-dynxtce
  (now tcsxtce-parse's run-time codec) became thread-safe; runs of a
  script that holds XTCE take turns, as its parameters' values carry
  from run to run. (This was `Rc` at first, as a script was meant to run
  on one thread; the rule changed in November 2026.)

### Inside a function

A function is given its context, its arguments and storage for its
result, as [conditions.md](conditions.html#where-functions-come-from)
says:

| Given | What it is |
|---|---|
| `ctx.at()` | where the `call` is in the script |
| `ctx.mission()` | the XTCE mission, if there is one |
| `args[i].bytes()` | an argument's bytes, borrowed, so nothing is copied |
| `out` | storage for the result, as long as the entry's longest result |

It returns how many bytes of `out` it wrote, or a `FunctionError`, which
ends the run with the function's message and the line of the `call`.
Because `out` was sized when the script was built, a function can give
a value while the script runs under `parsing-only`.

### Errors

The builders don't return errors. A syntax error in `eb_parse` text, a
pattern too big for `--max-match-memory`, a name that isn't bound
where it is used, or a `call` of a function that isn't in the table, or
with the wrong arguments, is kept in the tree, and `run` reports every one of
them, each at its line, before anything runs. A mismatch, a timeout or
a failed read ends the run, and `run` returns it.

### Statements of your own

The interface underneath every statement is the `Cmd` trait. A program
can implement it and wrap the result:

```rust
let script = login + Stmt::new(MyProbe::new()) + watch;
```

## C

### The functions

```c
typedef struct eb_stmt eb_stmt;		/* one statement */
typedef struct eb_stmts eb_stmts;	/* a list of statements */
typedef struct eb_arm eb_arm;		/* a try or an otherwise */

eb_stmts *eb_parse(const char *text);
eb_stmt *eb_send(const char *data);
eb_stmt *eb_expect(const char *pattern);
eb_stmt *eb_match(eb_arm *arm, ...);		/* ends with NULL */
eb_arm *eb_try(const char *pattern, eb_stmts *body);
eb_arm *eb_otherwise(eb_stmts *body);
eb_stmt *eb_loop(eb_stmts *body);

eb_stmts *eb_stmts_new(eb_stmt *stmt, ...);	/* ends with NULL */
eb_stmts *eb_stmts_add(eb_stmts *list, eb_stmt *stmt);
eb_stmts *eb_stmts_join(eb_stmts *list, eb_stmts *more);

eb_stmt *eb_stmt_ref(eb_stmt *stmt);
eb_stmts *eb_stmts_ref(eb_stmts *list);
void eb_stmt_unref(eb_stmt *stmt);
void eb_stmts_unref(eb_stmts *list);

typedef struct eb_functions eb_functions;	/* a table of functions */
typedef struct eb_context eb_context;	/* what a function is given */
typedef struct {
	const uint8_t *data;
	size_t len;
} eb_arg;					/* one argument */
typedef int (*eb_function)(const eb_context *ctx, void *state,
			   const eb_arg *args, size_t nargs,
			   uint8_t *out, size_t max, size_t *len);

eb_functions *eb_functions_builtin(void);
int eb_functions_add(eb_functions *table, const char *name,
		     const eb_arg_kind *kinds, size_t nkinds, size_t max,
		     eb_function fn, void *state, void (*free_state)(void *));

int eb_run(eb_stmts *script, eb_functions *functions,
	   const eb_config *config, const eb_io *io);
const char *eb_error(void);

eb_location eb_at(const eb_context *ctx);
```

C has no operator overloading, so `eb_stmts_add` appends a statement and
`eb_stmts_join` appends a list, in place of `+`.

### Who owns what

Every statement, list and arm is counted: it lives until its last
reference is dropped. The rules are the same for every function:

| Rule | Meaning |
|---|---|
| **A builder returns a new reference.** | The caller owns it, until it passes it on or drops it. |
| **Passing a reference gives it away.** | Every function that takes a statement, list, arm or table takes the caller's reference: `eb_match`, `eb_try`, `eb_otherwise`, `eb_loop`, `eb_stmts_new`, `eb_stmts_add`, `eb_stmts_join` and `eb_run`, which takes the script and the table. After the call, the caller must not use or drop it. |
| **To keep using one, take another reference first.** | `eb_stmt_ref` and `eb_stmts_ref` return another reference to the same thing, which is how a piece is used twice. |
| **What isn't passed on must be dropped.** | `eb_stmt_unref` and `eb_stmts_unref` drop a reference that was never given away. |
| **`eb_stmts_add` and `eb_stmts_join` return their first argument.** | It is the same list, with more on the end, so calls can be chained. |
| **A NULL body is an empty body.** | `eb_try(pattern, NULL)` is a `try` with nothing in its block. |
| **Builders never return NULL.** | A syntax error is kept in the tree and reported by `eb_run`, as in Rust. Running out of memory aborts the program, as it does in Rust. |
| **A function's `state` belongs to the table.** | When the table is dropped, after `eb_run`, `free_state` is called on it, if it isn't NULL. A program that keeps the state itself passes NULL, and the state must then stay valid until `eb_run` returns. |
| **An argument's bytes are borrowed.** | They are valid until the function returns. |
| **A name in the table can't be replaced.** | `eb_functions_add` fails for a name already in the table, built in or added. |

So a program that builds a script and runs it frees nothing: `eb_run`
takes the whole tree and the table, and drops them when it returns.

### Errors

`eb_run` returns `EB_OK`, `EB_EXIT_FAILURE` for a script that ran
`exit failure`, or `EB_ERROR`. After `EB_ERROR`, `eb_error` gives the
message, including every problem found in the tree. The message belongs
to the thread that called `eb_run`, and lasts until its next call.

### An example

```c
struct watch {
	unsigned lines;
};

static int log_line(const eb_context *ctx, void *state, const eb_arg *args,
		    size_t nargs, uint8_t *out, size_t max, size_t *len)
{
	struct watch *w = state;

	w->lines++;
	fwrite(args[0].data, 1, args[0].len, stdout);
	*len = 0;
	return EB_OK;
}

int run_watch(void)
{
	struct watch w = { 0 };
	eb_arg_kind value = EB_ARG_VALUE;
	eb_functions *functions = eb_functions_builtin();
	eb_stmts *script = eb_parse(LOGIN_TEXT);

	eb_functions_add(functions, "log_line", &value, 1, 0, log_line, &w,
			 NULL);
	eb_stmts_add(script, eb_send("\"tail -f /var/log/app\\n\""));
	eb_stmts_add(script,
		     eb_loop(eb_stmts_new(eb_match(
			     eb_try("\"READY\"",
				    eb_stmts_new(eb_break(), NULL)),
			     eb_try("$line = .{0,200}? 0x[0a]",
				    eb_parse("call log_line($line);")),
			     NULL), NULL)));

	if (eb_run(script, functions,
		   &(eb_config){ .mem_alloc = EB_PARSING_ONLY },
		   &(eb_io){ .kind = EB_TCP, .address = "device:23" }) !=
	    EB_OK) {
		fprintf(stderr, "%s\n", eb_error());
		return -1;
	}
	return w.lines;
}
```

## C++

C++ uses the same header as C, `expectb.h`: its C declarations compile as
C++ too, and the C++ classes are in the same file, under
`#ifdef __cplusplus`, in the namespace `expectb`, with the same `eb_`
names. There is no separate `.hpp`.

- **`Stmt`, `Stmts` and `Arm` are copyable.** Copying takes another
  reference, and the destructor drops it, so a C++ program never calls
  `eb_*_ref` or `eb_*_unref`. Reusing a piece is just using it again.
- **`+` joins** statements and lists, as in Rust.
- **`eb_match` and `eb_stmts` take their arguments directly,** as
  variadic templates, `eb_match(eb_try(...), eb_try(...))`. Because the
  types are copyable, a braced list works too.
- **Functions are any callable:** a lambda, a function, or an object
  with `operator()`, added to a `Functions` table. The table keeps it,
  and gives libexpectb a plain function, a pointer to the callable as
  its state, and a function to delete it.
- **Errors are exceptions,** `expectb::Error`, thrown by `run`.

```cpp
using namespace expectb;

unsigned lines = 0;
Functions functions = Functions::builtin();
functions.add("log_line", {Arg::Value}, 0,
              [&](const Context &ctx, Args args, Out out) {
                  ++lines;
                  std::fwrite(args[0].data(), 1, args[0].size(), stdout);
                  return 0;
              });

auto watch = eb_send(R"("tail -f /var/log/app\n")")
           + eb_loop(eb_match(
                 eb_try(R"("READY")", eb_break()),
                 eb_try("$line = .{0,200}? 0x[0a]",
                        eb_parse("call log_line($line);"))));

Expectb(functions).parsing_only().run(login + watch + eb_send(R"("exit\n")"),
                                      Io::tcp("device:23"));
```

## Python

```python
from expectb import Expectb, Functions, Io, eb_parse, eb_send, eb_match, \
    eb_try, eb_loop, eb_break

lines = 0

def log_line(ctx, line):
    global lines
    lines += 1
    print(line)
    return b""

functions = Functions.builtin()
functions.add("log_line", 1, 0, log_line)

login = eb_parse('''
    expect "login: ";    send "admin\\n";
    expect "Password: "; send "secret\\n";
    expect "$ ";
''')
watch = eb_send('"tail -f /var/log/app\\n"') + eb_loop(eb_match([
    eb_try('"READY"', eb_break()),
    eb_try('$line = .{0,200}? 0x[0a]', eb_parse("call log_line($line);")),
]))

Expectb(functions).run(login + watch + eb_send('"exit\\n"'),
                       Io.tcp("device:23"))
```

- **Lists and `+`** work as in Rust. A statement can be used in more
  than one place.
- **A function is any callable,** given its context and its arguments
  as `bytes`, copies, as Python requires. It returns `bytes`, which
  libexpectb copies into the result's storage. Bytes longer than the
  longest result given when it was added are an error, which ends the
  run.
- **Errors are exceptions:** `expectb.Mismatch`, `expectb.Timeout`, and
  `expectb.Error` for the rest.

### The GIL

- **A function takes the GIL** when it is called, and gives it back
  when it returns, like any Python code called from an extension.
- **`run` gives the GIL up** while it waits for input, so other Python
  threads run while a script waits on a slow peer.
- **Free-threaded Python,** the build without a GIL (3.13 and later),
  needs nothing different. A script still runs on the thread that built
  it.
- **A script may be used from any thread.** Statements are shared with
  `Arc`, as in Rust, and `Script` and `Xtce` may be made on one thread
  and used on another; runs of a script that holds XTCE take turns.
  (They were kept to the thread that made them until tcs-dynxtce became
  thread-safe, in November 2026.)

### Python versions

The bindings are built with PyO3, which supports Python 3 only. Python 2
reached its end of life in 2020, and PyO3 hasn't supported it for years.
The bindings are built against the stable ABI, `abi3`, so one wheel for
each platform serves every Python 3 release from PyO3's minimum onwards.
The minimum is set by the PyO3 release used, and is stated in the wheel
and in libexpectb(3). PyPy is supported too.

## Errors across languages

Unwinding must never cross from one language into another: a C++
exception or a Python exception unwinding through Rust frames, or a Rust
panic unwinding into C, is undefined behaviour or an abort. So each
boundary catches what is thrown at it and passes it on as an error:

| Thrown | Caught | Becomes |
|---|---|---|
| A Rust panic inside libexpectb | `catch_unwind` at every `extern "C"` function | `EB_ERROR`, with "internal error" and the panic's message |
| A C++ exception in a function | the wrapper's `try` around the call | the run stops; `run` throws **the same exception** again, kept in a `std::exception_ptr` |
| A Python exception in a function | the binding, when the function returns | the run stops; `run` raises **the same exception** again, with its traceback |
| A Rust panic in a Rust function | not caught: Rust to Rust is safe | the panic unwinds out of `run`, as any panic does |

So a program sees its own exception, unchanged, from `run`, as if the
function had been called directly.

The run doesn't carry on after an exception. A function that threw may
have left its own state half changed, and only the program knows how to
put that right.

Rust has an ABI, `extern "C-unwind"`, that lets unwinding pass between
Rust and C++ on purpose. It isn't used: an exception unwinding through
the executor in the middle of a statement would leave the session's
buffer and matcher in an unknown state, and catching at the boundary
costs nothing.

## Memory: what `parsing-only` means in each language

The counting allocator, from `allocation.md`, only sees allocations made
by Rust code:

| Program | Its functions allocate through | Checked under `parsing-only`? |
|---|---|---|
| Rust | Rust's global allocator | yes: libexpectb and the functions |
| C | `malloc` | libexpectb only |
| C++ | `new` and `malloc` | libexpectb only |
| Python | Python's own allocator | libexpectb only |

So in C, C++ and Python, `parsing-only` guarantees that libexpectb
allocates nothing while the script runs, and checks that, but can't
check the program's own functions. libexpectb(3) says so for each
language.

For C and C++, the gap could be closed later, by a hook the program
calls to report its own allocations, or by a `malloc` that counts them
when testing. For Python it can't be: the interpreter allocates as it
pleases. In Python, `parsing-only` means only that libexpectb doesn't
allocate.

## Approaches considered

- **Separate handles, run by the program in any order.** Each piece of
  compiled code was a handle the program executed when it liked. That
  couldn't enforce the order the pieces run in, which the script must
  set.
- **One coroutine, paused at piece boundaries.** The pieces made one
  program, and the program paused at each piece's end. A piece could
  open a `loop` and leave it to a later piece to close, so a pause could
  fall in the middle of a construct, which was hard to reason about.
- **Generating Rust, C, C++ or Python from scripts.** This needs the
  parser to understand each host language, a compiler and a link step
  to run a script, and generated code that the memory checks can't see.
- **Macros named after statements.** `try!`, `match!` and `loop!` can't
  be defined, because they are keywords. Macros with the `eb_` prefix
  could be added later, to check pattern text when the program is
  compiled.

## Implementation outline

| File | Change |
|---|---|
| `libexpectb/src/build.rs` (new) | `Stmt`, `Stmts` and `Arm`, the `eb_` builders, `+`, and the errors kept in the tree |
| `libexpectb/src/cmd.rs` | Statements shared with `Rc`; the `call` statement |
| `libexpectb/src/functions.rs` (new) | The table of functions, its built-in entries, and the closures' state |
| `libexpectb/src/lib.rs` | `Expectb::run` over a `Stmts`, checking the tree before it allocates |
| `libexpectb/src/parse.rs` (new) | The parser and the match budget, moved from expectb-cmd, so `eb_parse` can use them |
| `libexpectb/src/ffi.rs` (new) | The C functions, `catch_unwind` around each, and reference counting |
| `libexpectb/capi/include/expectb.h` | The one header for C and C++: the C declarations, which compile as C++ too, and the C++ classes under `#ifdef __cplusplus` |
| `libexpectb-python/` (new) | The PyO3 module, built with maturin |
| `expectb-cmd/src/main.rs` | Runs a script file through `eb_parse` and `Expectb::run`, as any other program would |
| `packaging/` | `libexpectb.so` and the headers in `-dev` packages; a Python wheel |
| `libexpectb/docs/libexpectb.3` | The interface for each language, ownership in C, errors across languages, and `parsing-only` in each |

## Implemented so far

The first layer of this design works today, in every language, on
scripts given as text:

| | C | C++ | Python | Rust |
|---|---|---|---|---|
| Parse a script | `eb_script_parse` | `expectb::Script` | `expectb.Script` | `libexpectb::script::Script::compile` |
| Check it allocates nothing while it runs, without running it, as `expectb -n` | `eb_script_check` | `Script::check` | `Script.check` | `Script::check_parsing_only` |
| Run it on an I/O object, written as on expectb's command line | `eb_run` | `Script::run` | `Script.run` | `libexpectb::io::open`, `Script::run` |
| Settings | `eb_options` | `expectb::Options` | keyword arguments | `Expectb::new` and its setters |
| Errors | `EB_ERROR`, `eb_error` | `expectb::Error` | `expectb.Error` | `Result` |

- **The parser moved into libexpectb,** from expectb-cmd, as the outline
  above has it, so that every language parses scripts the same way.
- **One way to compile and run.** `libexpectb::script::Script` compiles a
  script and runs it, holding its XTCE codec between runs; the expectb
  command and the C, C++ and Python libraries all use it, and
  `libexpectb::settings` reads the settings they share, so each
  front-end only converts its language's types.
- **`exit` no longer ends the process.** It ends the run, with its status,
  which each language returns: `EB_FAILURE`, `false` or `False`.
- **Where it lives:** the C library is the crate `libexpectb/capi`, built as
  `libexpectb.so` and `libexpectb.a`, and the Python package is the crate
  `libexpectb/python`, built with maturin. `make test-bindings` tests both,
  from C, C++ and Python.

- **The program's functions,** called with `call`: in C an array of
  `eb_function` in `eb_parse_options`, each with a body given the
  arguments as `eb_value`s and an `eb_result` to write to; in C++ a
  vector of `expectb::Function`, whose body is a `std::function` that
  returns a `std::string` or throws; in Python a dict of callables or
  `expectb.Function`s.
- **XTCE documents:** `eb_xtce_parse` in C, `expectb::Xtce` in C++ and
  `expectb.Xtce` in Python read a document with the crate
  `libexpectb/xtce`, as a Rust program does, and a script is parsed with
  it; NULL, `nullptr` or `None`, the default, means none. Each script
  keeps its own parameters' current values from run to run. The
  bindings, like `libexpectb/xtce`, build against the local tcs-xtce,
  `../tcs-xtce`, until the features they need are published.

Still to come: the builders, such as `eb_send` and `eb_match`.

## Open questions

1. **Procedures in scripts.** An expect(1) procedure can itself run
   `expect` and `send`. The program's functions here can't run
   statements: they compute a value, or do something outside the
   script. The expect(1)-like way to name a group of statements and run
   it from several places would be procedures written in the script
   itself. Are they wanted? (Answered: yes. Scripts have them, `fn` and
   `return`, as [procedures.md](procedures.html) describes; the builders
   `eb_fn` and `eb_return` wait for the statement builders here.)
2. **Event loops.** A run blocks until the script ends. Fitting a run
   into Rust `async`, Python `asyncio` or a C `poll` loop would need a
   non-blocking `Io`. Is that wanted, and how soon?
3. **The prefix in Python.** `eb_try` is natural in C. In Python,
   `expectb.try_` might read better. Should Python keep `eb_` for one
   vocabulary in every language?

## Settled in review

- There are no callbacks: `eb_callback` and `eb_set_var` are gone. A
  program's code is functions in the table, which the script calls with
  the `call` statement, written in expectb text.
