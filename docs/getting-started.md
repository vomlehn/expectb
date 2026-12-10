# Getting started with expectb

This page takes you from nothing to running your own expectb scripts:
building the `expectb` command, writing a script, seeing what happens
when the reply is not the one expected, and running one of the scripts
that come with expectb. Each step shows the command to type and what it
prints. It takes about ten minutes, most of it the first build.

The scripts here talk to programs that expectb starts itself, through
pipes, so you need no network server or device to follow along. Once a
script works, talking to a socket or a serial line instead is a matter
of naming a different I/O object on the command line.

If a step does not go as shown, see
[Troubleshooting](troubleshooting.html).

## Before you start

You need:

- Linux.
- git.
- Rust, from <https://rustup.rs>. expectb is built with the newest
  stable Rust, which rustup gives and keeps up to date; a
  distribution's own `cargo` may be too old.
- Python 3.10 or later, only for the last step, which runs a script
  from Python.

## 1. Get the source and build the command

1. Clone expectb with its two submodules, libexpectb and expectb-cmd:

       git clone --recurse-submodules https://github.com/vomlehn/expectb.git
       cd expectb

2. Build the command:

       cargo build --release -p expectb

   The first build fetches what expectb uses from crates.io and takes a
   minute or two. It ends with a line like:

       Finished `release` profile [optimized] target(s) in 27.57s

3. Check it:

       target/release/expectb --version

   It prints:

       expectb 0.1.0

4. Put it on your `PATH`, so that the rest of this page can call it
   `expectb`. For this shell only:

       export PATH="$PWD/target/release:$PATH"

   or, to keep it, copy it into `~/.cargo/bin`, which rustup put on your
   `PATH`:

       cargo install --locked --path expectb-cmd

## 2. Write a script and run it

A script sends bytes, expects a reply, and acts on what came back. Its
first argument is the script, and the rest name the I/O object it talks
over. Here the I/O object is `pipe`, which runs a program and talks to
its standard input and output; the program is `cat`, which sends back
whatever it is sent.

1. In a directory of your own, make a file `hello.expectb` holding:

       send "hello\n";
       expect "hello\n";
       println "cat answered hello";

2. Run it against `cat`:

       expectb hello.expectb pipe cat

   It prints:

       hello
       cat answered hello

   The first line is what `cat` sent back: expectb shows what it reads
   as it reads it, unless the script says `config log_user = false;`.
   The second is the script's `println`.

3. Check how it ended:

       echo $?

   It prints `0`: the script ran to its end. That exit status is what
   makes expectb useful in a test suite or a CI job.

## 3. See what happens when the reply is wrong

1. Make `wrong.expectb`, which expects a reply `cat` will never send:

       send "hello\n";
       expect "goodbye\n";
       println "never printed";

2. Run it:

       expectb wrong.expectb pipe cat

   After ten seconds it prints:

       hello
       expectb: Execution failed: Timed out waiting for "goodbye\n", received "hello\n"

   and `echo $?` prints `1`. The message gives what the script waited
   for and what came instead, as a script would write them. Bytes that
   aren't text are given as a hex string, such as `0x[80 01]`.

3. Ten seconds is the default timeout. `-t` changes it:

       expectb -t 2 wrong.expectb pipe cat

   fails the same way after two seconds.

## 4. Act on whichever reply comes

`expect` takes one reply. `match` takes the first of several, with a
`try` for each, and `timeout` for when none comes.

1. Make `upper.expectb`:

       send "ping\n";
       match within 2 {
           try($_) "PING\n" {
               println "got PING";
           }
           try($_) "ping\n" {
               println "got ping, in lower case";
           }
           timeout {
               eprintln "no answer";
               exit failure;
           }
       }

   Each `try` binds what it matched to the name in its parentheses;
   `$_` is the name for a match the script has no use for. `within 2`
   gives this `match` two seconds.

2. Run it against `tr`, which answers in capitals:

       expectb upper.expectb pipe tr a-z A-Z

   It prints:

       PING
       got PING

3. Run it against `cat`:

       expectb upper.expectb pipe cat

   It prints:

       ping
       got ping, in lower case

4. Run it against `sleep 5`, which never answers:

       expectb upper.expectb pipe sleep 5

   After two seconds it prints `no answer`, and `echo $?` prints `1`,
   from the `exit failure`.

## 5. Run one of the examples

The `examples` directory of the checkout holds scripts for sockets, for
serial lines, for expect(1)'s own examples and for XTCE. `test` holds
what each one talks to. From the top of the checkout:

    expectb examples/sensor-pipe/sensor-pipe.expectb pipe test/bin/sensor-pipe

talks a binary protocol, with checksums and CRCs, to a Python program
that plays a temperature sensor. It prints:

    first: 21.5 C
    reading: 21.8 C
    reading: 22.1 C
    change: 0.6 C

Read `examples/sensor-pipe/sensor-pipe.expectb` to see how: its comments
explain each part. [The tests' README](../test/README.html) says what
every example talks to and how to run it.

## 6. Run a script from Python

libexpectb, the library the command is built on, runs scripts from
Rust, C, C++ and Python programs too. For Python it is the `expectb`
package.

1. Make a virtual environment, so that nothing is installed into the
   system's Python:

       python3 -m venv ~/expectb-venv
       . ~/expectb-venv/bin/activate

2. Install the package:

       pip install expectb

   PyPI publication is pending. Until expectb is on PyPI, pip answers
   `No matching distribution found for expectb`, and you build the
   package from the top of the checkout instead, with maturin, the tool
   that builds it:

       pip install maturin
       (cd libexpectb/python && maturin build --release)
       pip install libexpectb/python/target/wheels/expectb-*.whl

3. Make `first.py`:

       import expectb

       script = expectb.Script('send "hello\\n"; expect "HELLO\\n";')
       ok = script.run("pipe", ["tr", "a-z", "A-Z"])
       print("script succeeded:", ok)

4. Run it:

       python first.py

   It prints:

       HELLO
       script succeeded: True

## Where to go next

- [expectb(1)](expectb.1.html) is the full manual for the command: its
  options, every kind of I/O object (sockets, serial lines, FIFOs, file
  descriptors, files), and the script language, under COMMAND FILES and
  MATCHING.
- [libexpectb(3)](libexpectb.3.html) is the manual for the library, from
  C, C++, Python and Rust.
- [Troubleshooting](troubleshooting.html) lists the messages you may
  meet and what to do about each.
