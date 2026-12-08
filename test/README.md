# Tests of the examples

Each directory here runs the scripts of the directory of the same name
in [examples](../examples): `test/expect-man/rlogin` runs
`examples/expect-man/rlogin.expectb`, and `test/mask-sock/mask-sock`
runs `examples/mask-sock/mask-sock.expectb`. Each starts whatever its
script talks to and runs expectb on it, and can be run from anywhere.

[bin](bin) holds the tools they share:

| Tool | What it does |
|---|---|
| `run-tests` | runs every script of some directories, as `test/bin/run-tests expect-man`, or of all of them, and says which passed, failed or were skipped; options after `--` go to each script |
| `expect-man.sh` | the shell functions the expect-man scripts use |
| `responder.py` | plays the program each expect(1) example talks to, and logs what it receives |
| `http.sh` | the shell function the http scripts use |
| `fake-login` | plays rlogin's other end: asks for a password, `secret`, then runs `sh` |
| `sensor-pipe` | plays sensor-pipe's sensor on its standard input and output, with readings that are the same each run |

The socket scripts start a UDP listener or responder with `nc` or
Python for their script to talk to. `sensor-sock` shows typed values
and expressions: its responder plays a sensor that answers a request
carrying a big-endian sequence number and a checksum with a reading, its
flags and a CRC.

`sensor-pipe` shows procedures, `fn`, `call` and `return`, on the same
protocol, through a pipe to `bin/sensor-pipe`, so it needs no network;
it checks what the script prints, as the readings don't change from run
to run.

## two-hosts

`test/two-hosts/two-hosts` runs expectb's UDP and TCP sockets, over IPv4
and IPv6, between two hosts, as a test on one host can't find everything:
a UDP socket bound to localhost works there, but can't reach another
host. It has no script in `examples`.

The hosts are two network namespaces, each with its own interfaces,
addresses, routes and ports, joined by two virtual Ethernet cables, so it
needs no virtual machine or image, and nothing leaves this machine. Each
check is made over both IPv4 and IPv6. The
far host answers with the address it was called from, so the test checks
that expectb used the cable that leads there. It needs unprivileged user
namespaces, podman where AppArmor refuses those, as on Ubuntu, or root,
and is skipped without any of them.

    test/bin/run-tests two-hosts

## http

`test/http/fetch-v4` and `test/http/fetch-v6` fetch `http://example.com/`
over the Internet with `examples/http/fetch.expectb`, over IPv4 and over
IPv6: it sends an HTTP/1.0 GET over a TCP connection to port 80, and
checks for a 200 status line, the end of the headers, then the page's
`Example Domain` title and its end. example.com is kept by IANA for
documentation and examples, and serves its short page over plain HTTP.
`fetch-v6` is skipped where there is no IPv6 route to the Internet.

    test/bin/run-tests http

## ping

`test/ping` is a Rust program, not a shell script, as it opens the
socket its scripts talk over:

    cargo run --manifest-path test/ping/Cargo.toml -- [-c count] v4|v6 host

It pings the host as ping(8) does, until it is stopped or `-c` times,
with [examples/ping](../examples/ping)'s `pingv4.expectb` or
`pingv6.expectb`:

- It reads `examples/ping/icmp.xtce`, the XTCE of ICMP's and ICMPv6's
  echo messages, with tcs-xtce's callbacks, and gives the script what it
  says as variables: the request's and the reply's Type and their Code,
  from the containers' restriction criteria, and a value of each other
  field, of the expectb type the field's XTCE type gives, such as
  `u16be` for SequenceNumber.
- It opens an ICMP or ICMPv6 socket, on Linux an unprivileged "ping"
  socket, which the kernel fills in the checksum and identifier of,
  connects it to the host, and runs the script with it as its I/O
  object.

Once expectb reads XTCE itself, the scripts will name the containers,
and `test/ping` will only open the socket.

`cargo test --manifest-path test/ping/Cargo.toml` checks how it reads
the XTCE, runs both scripts on replies read from a file, and pings
127.0.0.1 and ::1, skipping a family that can't be pinged, as where
net.ipv4.ping_group_range leaves the user out or IPv6 is turned off.

It builds on its own, not in expectb's workspace, as for now it needs
[tcs-xtce](https://github.com/vomlehn/tcs-xtce) checked out beside
expectb, at `../tcs-xtce`: the callbacks it uses aren't yet in the
version on crates.io.

## ping-xtce

`test/ping-xtce` pings as `test/ping` does, with
[examples/ping-xtce](../examples/ping-xtce)'s scripts, which build and
read the messages with XTCE rather than typed values: each request is a
value of the type `/ICMP/V4/EchoRequest`, given its fields as
`{ SequenceNumber = $seq; Data = ...; }`, each reply is expected as one
of the type `/ICMP/V4/EchoReply`, whose pattern the XTCE gives, and
the reply's `$reply.SequenceNumber` and `$reply.Data` are checked
against the request's, or the same in `/ICMP/V6`. Each request's Data
is different, so a payload that comes back changed is caught:

    cargo run --manifest-path test/ping-xtce/Cargo.toml -- [-c count] v4|v6 host

It reads `examples/ping/icmp.xtce` with tcsxtce-parse's run-time
codec, and gives it to libexpectb as an `Xtce`, which the
scripts' names are looked up in and their packets packed and unpacked
with. `cargo test --manifest-path test/ping-xtce/Cargo.toml` tests it as
test/ping's tests test that. Like test/ping, it builds on its own, with
tcs-xtce checked out beside expectb, as tcsxtce-parse isn't on
crates.io yet.

## ping-common

`test/ping-common` is the code `test/ping` and `test/ping-xtce` share:
their command line, the ICMP or ICMPv6 socket they open, the run of a
script with it, and their tests' helpers. It builds on its own too, and
`cargo test --manifest-path test/ping-common/Cargo.toml` tests how it
reads the command line.

## ftp

`test/ftp` is a Rust program that runs both ends of an FTP retrieval
(RFC 959) in one process, with four copies of expectb, each on a thread
of its own with a connection of its own, running
[examples/ftp](../examples/ftp)'s scripts:

    cargo run -p expectb-ftp

The client logs in, enters passive mode and asks for `lorem.txt`. The
server sends it a line a second, from the lorem ipsum text written in
`server-data.expectb`, starting again if it runs out, until the abort
comes. Once three lines have arrived, the client sends `ABOR`; the
server stops sending at once, closes the data connection, and answers
426 and 226.

The copies signal one another through two functions the program gives
them, over one table of events under a mutex: `call signal(event);`
sets an event, and `call wait(event, seconds)` gives `true` as soon as
it is set, or `false` when the seconds pass. The server's data copy
sends a line, then waits a second for `aborted`, which both paces it and
stops it. When a copy's run ends, the program closes its connection and
sets its `_done` event; if it failed, every wait fails, so the others
don't wait out their time.

`cargo test -p expectb-ftp` runs the exchange over IPv4 and IPv6, which
takes about three seconds, and checks the events and the EPSV reply.

## xtce-samples

`test/xtce-samples/load-samples` loads the public XTCE documents
tcs-xtce checks itself against with `expectb -x`, each alone, and each
mission split across several of them all together, and checks that each
loads, or is refused with the message in `expected.txt`. tcs-xtce's
`make samples-check` downloads the documents into its
`tests/external/files`; without them, or without the tcs-xtce checkout
beside expectb's, the test is skipped. `load-samples --update` rewrites
`expected.txt`.

A document that breaks the XTCE schema is refused, as tcs-xtce refuses
it, and so is one with anything expectb's XTCE doesn't support: a
reference to what another document defines, unless that document is
given too, a member that takes the rest of a packet, or what only the
Yamcs dialect of XTCE allows, which neither tcs-xtce nor expectb reads.

## The expect(1) man page examples

Each `.expectb` script in [examples/expect-man](../examples/expect-man)
is the expectb version of an example in the expect(1) man page (Expect
5.45). It starts with the expect(1) code in a comment, says what the
code does, and lists where expectb differs.

They are run the way an expect(1) script is run: from a terminal, with
the program the script talks to on a pseudo-terminal, as expect(1)'s
`spawn` would run it. expectb doesn't start programs itself, so
`run-on-pty`, an example of expectb-cmd's that isn't installed, which
`cargo build --example run-on-pty` builds into `target/debug/examples`,
starts the program on a pseudo-terminal and runs expectb with
the terminal's other side as file descriptor 3, which expectb's `fd` I/O
type takes:

    run-on-pty python3 test/bin/responder.py send-hello log -- \
        expectb examples/expect-man/send-hello.expectb fd 3

which is what `test/expect-man/send-hello` does. To run them all:

    test/bin/run-tests expect-man

`rlogin` and `secure-telnet` ask you for a password, as their expect(1)
versions do, and are skipped with no terminal. `cargo test --test
expect_man` runs every example as a test, typing the passwords itself at
a pseudo-terminal it runs expectb on.

`rlogin` logs in to a real shell: `fake-login` asks for a password,
`secret`, then runs `sh`. To use that shell yourself once the script has
logged in, as an expect(1) script would with `interact`, run:

    test/expect-man/rlogin --interact

and type `exit` to end. `--interact` is an expectb option: after a
script succeeds, it connects the terminal to the I/O object until the
other end closes.

| Script | expect(1) example |
|---|---|
| `send-hello` | `send "hello world\r"` |
| `login-glob` | `expect` with busy, failed, "invalid password", timeout and connected |
| `login-regexp` | the same, using `-re "failed\|invalid password"` |
| `leftover` | `expect "cd"` given `abcdefgh\n`, leaving `efgh\n` |
| `indices` | `expect -indices -re "b(b*).*(k+)"` |
| `rlogin` | the rlogin fragment using `exp_continue`, which expectb writes `expect continue` |
| `send-human` | `send -h` with two `send_human` settings |
| `secure-telnet` | `sleep 5` before sending a password that isn't prompted for |
| `uart-speed` | retrying with `\r` until a slow serial interface gives a prompt |

## Usage examples

The man page's `#!/usr/bin/expect -f` line works for expectb too, since
`#` starts a comment. With `#!/usr/bin/expectb -f` as the first line, a
script is run as `./script.expectb io-type io-args`, such as
`run-on-pty program -- ./script.expectb fd 3`.

`expect -c "strace 4" script.exp` traces the commands a script runs. In
expectb, `-v` prints each command as it is executed:
`expectb -v script.expectb socket:...`.

## Examples with no expectb version

These depend on things expectb doesn't do, because it tests one protocol
connection rather than driving programs for a user:

- The `fork` and `disconnect` examples, which run in the background and
  ask the user for a password with `expect_user`.
- `expect -i $proc2 ...` and `expect_before -info -i $proc`: expectb has
  only one I/O object.
- `expect_after` on `$user_spawn_id`, and the `interact` examples with
  patterns and actions of their own, such as `~g` or Ctrl-Z: expectb's
  `--interact` only passes everything through, as a plain `interact`
  does.
- `spawn login` and `spawn tip modem` with `interact -u`, and `overlay`:
  expectb doesn't start programs on a pseudo-terminal; something outside
  it, such as `run-on-pty`, does.
- `if {[info vars tty_spawn_id]}`, reading a password with `stty -echo`,
  `timestamp` formats, and `trap`: these are about the terminal, the
  user and signals, not the connection.
