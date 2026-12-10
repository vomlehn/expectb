# Troubleshooting expectb

Each entry starts with what you see, as expectb or the tool before it
prints it, and says what it means and what to do. expectb reports an
error on standard error, starting `expectb:`, and exits 1; for a
mistake in the command line, it exits 2.

## Getting and building it

### ``error: failed to load manifest for workspace member `.../libexpectb` ``, building

The clone has no submodules: it was made without
`--recurse-submodules`. In the checkout, run
`git submodule update --init`, then build again.

### `expectb: command not found`

The command is not on your `PATH`. Either run it as
`target/release/expectb` from the top of the checkout, add that
directory to `PATH`, or copy it into `~/.cargo/bin` with
`cargo install --locked --path expectb-cmd`, as
[Getting started](getting-started.html) shows.

### `ERROR: No matching distribution found for expectb`, from pip

PyPI publication is pending: the Python package is not on PyPI yet.
Build it from a checkout and install the wheel, as
[Getting started](getting-started.html#6-run-a-script-from-python)
shows.

### `error: externally-managed-environment`, from pip

Your system's Python takes packages only from the distribution. Make
a virtual environment with `python3 -m venv`, activate it, and install
into that.

### `ModuleNotFoundError: No module named 'expectb'`

The package is installed in a virtual environment that is not active
in this shell. Activate it, with `. <venv>/bin/activate`, and run the
program again.

## Starting a script

### `expectb: Unable to read command file hello.expectb: No such file or directory (os error 2)`

There is no script of that name where expectb looked. The script is
the first argument, and a relative name is taken from the directory
you are in.

### `expectb: No I/O type given: ...`

The command line ends after the script. Name the I/O object to talk
over after it, such as `pipe cat` or
`socket:inet,stream,tcp 127.0.0.1:7000`; expectb(1) lists them under
I/O OBJECTS.

### `expectb: Unknown I/O type "nosuchtype"; ...`

The word after the script is not an I/O type. Check its spelling
against expectb(1)'s I/O OBJECTS.

### `error: Found argument '-u' which wasn't expected, or isn't valid in this context`

A program run with `pipe` was given an option, and expectb took it as
one of its own. Put `--` before the program's arguments:
`expectb script.expectb pipe -- sed -u p`.

### `expectb: Unable to create pipe I/O object: Unable to open nosuchprog: No such file or directory (os error 2)`

The program after `pipe` is not on your `PATH`. Give its path, or
check its name.

### `expectb: Unable to create socket I/O object: Unable to connect to 127.0.0.1:1: Connection refused (os error 111)`

Nothing is listening at that address and port. Start the program the
script talks to first, and check the address, the port, and TCP or
UDP in the I/O type.

### `expectb: Unable to create tty I/O object: Unable to open /dev/ttyUSB0: No such file or directory (os error 2)`

There is no such serial device. `ls /dev/tty*` shows those there are;
a USB adapter appears when it is plugged in. `Permission denied` in
place of `No such file or directory` means you are not in the group
that owns the device, usually `dialout`.

## Errors in a script

### ``expectb: Parse error: Line 3: column 10: `"PING\n"` can't come here; expected `(` ``

The script is not written as the language allows at that line and
column: what is there can't come at that point, and the message says
what could have. Here a `try` lacks the name it binds what it matched
to, as `try($_) "PING\n" { ... }` needs. When many things could have
come, the message lists the few most often missing and counts the rest.

### `expectb: Parse error: Line 1: column 7: the script ends in the middle of a command, ...`

The script ended before the command it was in was finished, most often
one missing its closing `;`.

## When the script runs

### `expectb: Execution failed: Timed out waiting for "goodbye\n", received "hello\n"`

An `expect` did not see what it was waiting for within the timeout,
10 seconds unless `-t` gives another. The message gives the pattern it
waited for and what had arrived instead, as a script would write them:
a text string where the bytes are text, and a hex string, such as
`0x[80 01]`, where they aren't. If it received nothing, the other end did not answer, or holds
its output in a buffer: run a program under `pipe` with its option
for unbuffered output, if it has one, such as `sed -u`. If something
else arrived, the pattern does not match it; see expectb(1)'s
MATCHING. Use `match` with a `timeout` clause, as
[Getting started](getting-started.html#4-act-on-whichever-reply-comes)
shows, to decide yourself what to do when no reply comes.

### The script prints what it reads, and you did not ask it to

expectb shows what it reads unless the script says
`config log_user = false;`, which a script reading binary data wants.
