# Design: using libexpectb from Rust, C, C++ and Python

Status: implemented, and described in libexpectb(3). Building a script
from statements in the program, with a builder for each statement, was
designed here too, and was dropped on 2026-12-06: a program gives its
script as expectb text, which covers what the builders would have done.

This document describes how programs in Rust, C, C++ and Python use
libexpectb: they parse a script from expectb text, give it functions of
their own, which the script calls with the `call` statement, and run it.
It builds on the allocation design, in `allocation.md`, the
captures design, in `captures.md`, and the functions of
`conditions.md`.

## Goals

1. Let a program run a script given as expectb text, and give it
   functions of its own, which the script calls wherever a statement
   can go.
2. Have the script set the order things run in, so that nothing can be
   run out of order.
3. Give Rust, C, C++ and Python the same vocabulary, as far as each
   language allows, in that order of priority.
4. Keep simple things simple: a function that only does something
   returns no bytes, and a script that is all expectb text is one call.

expect(1) is written in Tcl, so its scripts are Tcl and the program's
code is just a Tcl procedure, called by name. expectb has its own
language, so the program's code is a function in a table, which a script
calls by name with `call`, as an expect(1) script calls a procedure.

## The model

A script is expectb text, parsed by the library, then run:

- **The program's code is functions,** in the table of functions that
  [conditions.md](conditions.html#where-functions-come-from) describes,
  given when the script is parsed. The script calls them with
  `call f(...);` or `$x = call f(...);`, which can go anywhere a
  statement can go, including inside a `try` or a `loop`. There are no
  callbacks besides.
- **The script handles flow.** Loops, branches, `break` and `exit` are
  written in the script, as in a script file. A function computes a
  value, true or false, or does something and returns no bytes; it
  doesn't change the flow. A function that fails ends the run with its
  error.
- **Running** sizes and allocates everything the script needs, then runs
  it to the end, or to an `exit` or an error.

## Python

- **A function is any callable,** given its arguments, copies, as
  Python requires. It returns `bytes`, or, for a boolean function,
  `True` or `False`.
- **Errors are exceptions,** `expectb.Error`.

### The GIL

- **A function takes the GIL** when it is called, and gives it back
  when it returns, like any Python code called from an extension.
- **`run` gives the GIL up** while it waits for input, so other Python
  threads run while a script waits on a slow peer.
- **Free-threaded Python,** the build without a GIL (3.13 and later),
  needs nothing different. A script still runs on the thread that built
  it.
- **A script may be used from any thread.** `Script` and `Xtce` may be made on
  one thread and used on another; runs of a script that holds XTCE take turns.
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

C and C++ use no exceptions, as embedded systems don't: every call
returns an `eb_status`, a code and where the error is (an argument, an
element of it, a field, an XTCE document's name, a line and a column),
by value, with what it makes through out-parameters, and keeps no error
state between calls. `eb_status_text` makes a description from a status,
into the caller's buffer, as `snprintf` does. The C++ classes return the
same `eb_status`, and the header builds with `-fno-exceptions`. A C or
C++ function a script calls returns 0, or another value to fail the
call.

Unwinding must still never cross from one language into another: a
Python exception unwinding through Rust frames, or a Rust panic
unwinding into C, is undefined behaviour or an abort. So each boundary
catches what is thrown at it and passes it on as an error:

| Thrown | Caught | Becomes |
|---|---|---|
| A Rust panic inside libexpectb | `catch_unwind` at every `extern "C"` function | `EB_ERR_INTERNAL` |
| A Python exception in a function | the binding, when the function returns | the run stops; `run` raises **the same exception** again, with its traceback |
| A Rust panic in a Rust function | not caught: Rust to Rust is safe | the panic unwinds out of `run`, as any panic does |

Table: What a thrown error becomes

So a Python program sees its own exception, unchanged, from `run`, as if
the function had been called directly.

The run doesn't carry on after a function fails. A function that failed
may have left its own state half changed, and only the program knows how
to put that right.

Rust has an ABI, `extern "C-unwind"`, that lets unwinding pass between
Rust and C++ on purpose. It isn't used: an exception unwinding through
the executor in the middle of a statement would leave the session's
buffer and matcher in an unknown state.

## Memory: what `parsing-only` means in each language

The counting allocator, from `allocation.md`, only sees allocations made
by Rust code:

| Program | Its functions allocate through | Checked under `parsing-only`? |
|---|---|---|
| Rust | Rust's global allocator | yes: libexpectb and the functions |
| C | `malloc` | libexpectb only |
| C++ | `new` and `malloc` | libexpectb only |
| Python | Python's own allocator | libexpectb only |

Table: How each program allocates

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

- **A builder for each statement,** `eb_send`, `eb_match`, `eb_loop` and
  so on, joined into lists in the program. It was designed and dropped:
  a script given as text does the same, in the language's own syntax,
  with one parser and no second vocabulary to keep in step with it.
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

## What is implemented

In every language:

| | C | C++ | Python | Rust |
|---|---|---|---|---|
| Parse a script | `eb_script_parse` | `expectb::Script` | `expectb.Script` | `libexpectb::script::Script::compile` |
| Check it allocates nothing while it runs, without running it, as `expectb -n` | `eb_script_check` | `Script::check` | `Script.check` | `Script::check_parsing_only` |
| Run it on an I/O object, written as on expectb's command line | `eb_run` | `Script::run` | `Script.run` | `libexpectb::io::open`, `Script::run` |
| Settings | `eb_options` | `expectb::Options` | keyword arguments | `Expectb::new` and its setters |
| Errors | `eb_status`, `eb_status_text` | `eb_status`, `expectb::text` | `expectb.Error` | `Result` |

Table: What is implemented in each language

- **The parser is in libexpectb,** not expectb-cmd, so that every language
  parses scripts the same way.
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
  vector of `expectb::Function`, whose body is a `std::function` given
  a `std::string` to put its result in, returning 0 or a failure; in
  Python a dict of callables or
  `expectb.Function`s.
- **XTCE documents:** `eb_xtce_parse` in C, `expectb::Xtce` in C++ and
  `expectb.Xtce` in Python read a document with the crate
  `libexpectb/xtce`, as a Rust program does, and a script is parsed with
  it; NULL, `nullptr` or `None`, the default, means none. Each script
  keeps its own parameters' current values from run to run. The
  bindings, like `libexpectb/xtce`, build against tcs-xtce's
  `tcsxtce-parse` from crates.io.

## Open questions

1. **Procedures in scripts.** An expect(1) procedure can itself run
   `expect` and `send`. The program's functions here can't run
   statements: they compute a value, or do something outside the
   script. The expect(1)-like way to name a group of statements and run
   it from several places would be procedures written in the script
   itself. Are they wanted? (Answered: yes. Scripts have them, `fn` and
   `return`, as [procedures.md](procedures.html) describes.)
2. **Event loops.** A run blocks until the script ends. Fitting a run
   into Rust `async`, Python `asyncio` or a C `poll` loop would need a
   non-blocking `Io`. Is that wanted, and how soon?

## Settled in review

- There are no callbacks: `eb_callback` and `eb_set_var` are gone. A
  program's code is functions in the table, which the script calls with
  the `call` statement, written in expectb text.
