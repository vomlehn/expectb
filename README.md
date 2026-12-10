# expectb
expectb runs scripts that hold a conversation over an I/O object, such as a
network socket, a serial line, a FIFO or a file. It follows expect(1): a
script sends bytes, expects a reply that matches a pattern, and acts on
what came back. Unlike expect(1), it works in bytes rather than terminal
text, and the memory a script needs for its input and matching is worked
out when the script is parsed and allocated before it runs, so it doesn't
grow while the script runs. It is the `expectb` command, in `expectb-cmd`,
and the library it is built on, `libexpectb`.

![A script, and optionally an XTCE document, go into libexpectb, which
the expectb command or a Rust, C, C++ or Python program calls. The lexer
and parser make commands, the resolver checks and sizes them, and the run
time sends and expects on an I/O object, with bit errors if config asks
for them, to the software or device under
test.](docs/expectb-overview.svg)

Figure: How expectb runs a script

It has two uses:

- **As a test tool,** a script plays the other end of a protocol, and
  expectb exits with a failure status as soon as the software under test
  says something unexpected, which suits it to CI. This makes expectb a
  tool for protocol verification: a script can check, exchange by
  exchange, that an implementation does what its protocol requires.
- **As a communications tool,** the same scripts carry out canned
  exchanges, such as logging in, configuring a device or polling for a
  status. Through libexpectb, a Rust, C, C++ or Python program can run them
  as part of its own work, giving the scripts functions of its own to call.

Two things make it suited to verifying protocols:

- **Bit-for-bit protocol definitions.** A script can use an
  [XTCE](https://www.omg.org/spec/XTCE/) document, which specifies each
  piece of a protocol bit for bit: every field's size, encoding, byte
  order and position, and the values that tell one message from
  another. The script then builds, matches and reads messages by their
  XTCE names instead of writing their bytes out by hand, and every name
  and value is checked against the document when the script is parsed.
  See [the XTCE design](docs/xtce.html).
- **Bit error injection:** a bit error rate, set with `config input_ber`
  and `config output_ber`, separately for input and output, as a
  floating-point value such as `1e-6`, and `config ber_seed` to repeat a
  run's errors.
  A datagram that would hold an error, judged by its whole size on the
  link, headers included, is dropped, and on a stream bits are flipped
  with that probability. It shows how the software under test copes
  with a noisy link, where the protocol has no error detection or
  correction of its own to hide the errors.

## Status

> **Warning:** expectb is an alpha release. It is not fully tested, it is
> not feature complete, and it is subject to rapid change. Comments and
> contributions are encouraged, even at this stage: open an issue at
> https://github.com/vomlehn/expectb/issues.

Nothing is published yet. The crates are `publish = false`, as expectb
is used from its checkout; PyPI publication of the Python package is
pending; and the C and C++ library's `.deb` and `.rpm` packages are built
from the checkout. So expectb is installed by building it, as below.

## Installing

1. Install Rust from <https://rustup.rs>, and git.
2. Clone expectb with its submodules, and build the command:

       git clone --recurse-submodules https://github.com/vomlehn/expectb.git
       cd expectb
       cargo build --release -p expectb

3. Check it: `target/release/expectb --version` prints `expectb 0.1.0`.
4. Put it on your `PATH`: add `target/release` to it, or run
   `cargo install --locked --path expectb-cmd`, which copies it into
   `~/.cargo/bin`.

For Python, in a virtual environment:

    pip install expectb

PyPI publication is pending. Until expectb is on PyPI, pip answers
`No matching distribution found for expectb`; build the package from the
checkout instead, as
[Getting started](docs/getting-started.html#6-run-a-script-from-python)
shows.

For C and C++, build the library's `.deb` or `.rpm` packages and install
them, as [Installation packages](#installation-packages) says, or build
the library in the checkout, as
[Using libexpectb from C, C++ and Python](#using-libexpectb-from-c-c-and-python)
says.

## Getting started

[Getting started](docs/getting-started.html) takes you step by step from
building expectb to writing scripts, running them against programs it
starts itself, and running one from Python, showing what each step
prints.

### An example

This script, `examples/echo-sock/echo-sock.expectb` cut short, says hello
and expects the answer in capitals, then pings and acts on the reply,
failing on anything it does not expect:

```
send "hello\r\n";
expect "HELLO\r\n";

send "ping\r\n";
match {
    try($_) "PONG\r\n" {
        println "got PONG";
    }
    otherwise {
        println "unexpected reply";
        exit failure;
    }
}
```

It is run against the program it talks to, here one on a UDP socket:

```
expectb echo-sock.expectb socket:inet,dgram,udp 127.0.0.1:7000
```

## Using it

### Documentation

[The documentation index](docs/index.html) links to everything:
[Getting started](docs/getting-started.html),
[Troubleshooting](docs/troubleshooting.html), the manual pages, and the
implementation notes and design documents, starting with
[the overall design](docs/design.html). The manual pages are:

- [expectb(1)](docs/expectb.1.html): the `expectb` command, its options,
  I/O objects and the syntax of its scripts
- [libexpectb(3)](docs/libexpectb.3.html): the library `expectb` is built
  on

Each of expectb's packages has a page, made from the README that
crates.io or PyPI would show; none is published yet, and the crates are
`publish = false`, as expectb is used from its checkout:

- [expectb](docs/packages/expectb.html), the crate: the command
- [libexpectb](docs/packages/libexpectb.html), the crate: the library
- [expectb](docs/packages/expectb-python.html), the Python package

### Using libexpectb from C, C++ and Python

libexpectb runs scripts for other programs, as the `expectb` command does.
libexpectb(3) describes it for each language:

- **C and C++** include one header, `libexpectb/capi/include/expectb.h`,
  whose declarations compile as C11 and as C++, with C++ classes in the
  same file, and link with `-lexpectb`, or `pkg-config --libs expectb`
  once it is installed. `make -C libexpectb/capi lib` builds
  `libexpectb.so` and `libexpectb.a` in `target/debug`, and `make -C
  libexpectb/capi install` installs the release build, the header,
  `expectb.pc` and libexpectb(3) under `PREFIX`, `/usr/local` unless set.
- **Python** imports the `expectb` package, built from
  `libexpectb/python` with maturin.
- **Rust** uses the `libexpectb` crate itself.

## Troubleshooting

[Troubleshooting](docs/troubleshooting.html) lists the messages expectb,
cargo, git and pip may give, and what to do about each.

## Building and testing

`cargo build --workspace` builds everything, and `make test` runs every
test. The sections below say what the examples' tests run, how the
installation packages are built, which tools each step needs, and how
the documentation is made.

`make test-bindings` builds the C, C++ and Python bindings and tests
each language. `make test`
runs every test: expectb's and libexpectb's, test/ftp's, the bindings',
test/ping's and test/ping-xtce's, and the examples', whose http tests
need the Internet.
`make test TESTS=name` runs only the expectb tests named, showing their
output.

### Examples and their tests

`examples` holds expectb scripts, each directory a group of them:
`examples/expect-man` the examples of expect(1)'s manual page, written
for expectb, and the others scripts for sockets. `test` mirrors it: for
each script, such as `examples/expect-man/rlogin.expectb`, a shell
script of the same name, `test/expect-man/rlogin`, starts what it talks
to and runs expectb on it. `test/bin` holds the tools they share, and
`test/bin/run-tests expect-man` runs every script of a directory. The
exceptions are `examples/ping`, ICMP echo with its XTCE, and
`examples/ping-xtce`, the same with scripts that use the XTCE, which
`test/ping` and `test/ping-xtce`, Rust programs, run over a socket they
open, and `examples/ftp`, both ends of an FTP retrieval that the client
aborts, which `test/ftp`, a Rust program, runs as four copies of expectb
on four threads that signal one another. See
[test/README.md](test/README.html).

### Installation packages

`make deb` builds `.deb`s for Ubuntu (and Debian), `make rpm` `.rpm`s
for Fedora, and `make packages` both, in `target/packages`. They hold
libexpectb's C and C++ library, split as each distribution splits a
library:

| Package | Ubuntu | Fedora | What it holds |
|---|---|---|---|
| runtime | `libexpectb0.1` | `libexpectb` | `libexpectb.so.0.1.0` and its soname's link, `libexpectb.so.0.1` |
| development | `libexpectb-dev` | `libexpectb-devel` | the link `-lexpectb` finds, `libexpectb.so`; the header `expectb.h`; the pkg-config file `expectb.pc`; libexpectb(3); the README; on Ubuntu, `libexpectb.a` too |
| static | in `libexpectb-dev` | `libexpectb-static` | the static library, `libexpectb.a` |

Table: The installation packages

The soname names the major version, or, before 1.0, the major and minor
versions, which change when a release breaks what came before; Ubuntu's
runtime package is named after it, so that two series can be installed
at once. The development package needs the runtime package of the same
version, and Fedora's static package needs its development package, as
each distribution has it. The libraries are in `/usr/lib/<multiarch>`
on Ubuntu and
`/usr/lib64` on Fedora, and each package has the licenses. They don't
hold the `expectb` command, which is installed from its crate. Either
format can be built on either distribution, but the library is linked
against the C library of the system it is built on, so build the
packages on the oldest release they should install on. The `.deb`s name
their maintainer from your `git config` name and email; set `MAINTAINER`
to change that.

Install them with `sudo apt install ./target/packages/libexpectb*.deb`
or `sudo dnf install ./target/packages/libexpectb-*.rpm`; a program that
only runs with the library needs just the runtime package.

The packages need only these tools to build; the "Required tools" table
below says more about each:

| Building | On Ubuntu | On Fedora |
|---|---|---|
| `make deb` | `sudo apt install make gzip dpkg-dev`, and Rust from <https://rustup.rs> | `sudo dnf install make gzip cargo dpkg` |
| `make rpm` | `sudo apt install make gzip rpm`, and Rust from <https://rustup.rs> | `sudo dnf install make gzip cargo rpm-build` |

Table: Building on Ubuntu and on Fedora

`make rpm-fedora` and `make deb-ubuntu` build the `.rpm`s and the `.deb`s
in throwaway Fedora and Ubuntu containers instead, from any distribution
with podman: they need nothing else installed, and each package is built
with its distribution's cargo and linked against its C library. They use
the latest `registry.fedoraproject.org/fedora` and
`docker.io/library/ubuntu` images; set `FEDORA_IMAGE` or `UBUNTU_IMAGE`
to use another release, such as `registry.fedoraproject.org/fedora:44` or
`docker.io/library/ubuntu:24.04`, and `CONTAINER=docker` to use Docker.
Ubuntu releases whose own `cargo` is too old, as 24.04's is, offer newer
ones as versioned packages, such as `cargo-1.97`; `deb-ubuntu` uses the
newest. Packages for different releases of one distribution have the same
name, so to keep several set `OUT`, from the `packaging` directory:

    make -C packaging deb-ubuntu \
            UBUNTU_IMAGE=docker.io/library/ubuntu:24.04 \
            OUT=../target/packages/ubuntu-24.04

The distribution's own `cargo` is enough for the packages, as on Fedora
here; `make test` also needs rustup, to check the Rust is the newest
stable. On Fedora, without `dpkg-shlibdeps`, the `.deb` depends only on
`libc6`.

`make wheel-manylinux` builds the Python package's wheel, and its source
distribution for systems no wheel fits, in maturin's manylinux2014
container, `ghcr.io/pyo3/maturin` (set `MATURIN_IMAGE` for another),
into `target/packages`. The wheel installs on any Linux with glibc 2.17
or later and any Python from 3.10 on, where one built on the host with
`maturin build` is tagged for the host's glibc alone. The source
distribution carries libexpectb, and Cargo fetches the rest from
crates.io, so it builds with only Rust installed. The package isn't
published yet: its "Private :: Do Not Upload" classifier makes PyPI
refuse it.

### Required tools

Keep this list up to date when a build step needs something new.

| Tool | Used for | Where to get it |
|---|---|---|
| Rust, stable channel, with `cargo` and `rustfmt` | building, testing and formatting | <https://rustup.rs>; `rustup component add rustfmt`. For just building the packages, the distribution's `cargo` also works (Ubuntu: `apt install cargo`; Fedora: `dnf install cargo`) |
| git | submodules and the pre-commit hook | your distribution, or <https://git-scm.com> |
| GNU make | all the build targets | your distribution (Debian/Ubuntu: `apt install make`) |
| Python 3 | `make test`, whose `tools/rust-current` checks the Rust is the newest stable, and which builds and tests the Python module; `make grammar`, which runs `docs/lalrpop2bnf.py` | your distribution, or <https://www.python.org> |
| A C and a C++ compiler (`cc`, `c++`) | `make test`, which tests libexpectb from C and C++ | Debian/Ubuntu: `apt install build-essential`; Fedora: `dnf install gcc gcc-c++` |
| maturin | building a wheel of the Python package, with `maturin build` in `libexpectb/python` | `pip install maturin`, or <https://www.maturin.rs> |
| mandoc | `make html`, the HTML man pages | Debian/Ubuntu: `apt install mandoc`; Fedora: `dnf install mandoc`; elsewhere <https://mandoc.bsd.lv> |
| pandoc | `make html`, `README.html` from this README | Debian/Ubuntu: `apt install pandoc`; Fedora: `dnf install pandoc`; elsewhere <https://pandoc.org> |
| gzip and man | `make doc`, the man pages; gzip also for the packages | your distribution (Debian/Ubuntu: `apt install gzip man-db`) |
| dpkg-deb and dpkg-shlibdeps | `make deb` | Ubuntu: `apt install dpkg-dev`; Fedora: `dnf install dpkg` (without `dpkg-shlibdeps`, the `.deb` depends only on `libc6`) |
| rpmbuild | `make rpm` | Fedora: `dnf install rpm-build`; Ubuntu: `apt install rpm` |
| tcs-xtce, checked out beside expectb as `../tcs-xtce` | only `make test`: a test of `expectb -x` reads its `tests/mission/demo.xtce`, and `test/xtce-samples`, skipped without them, the documents its `make samples-check` downloads; building and packaging take its `tcsxtce-parse` from crates.io | `git clone https://github.com/vomlehn/tcs-xtce ../tcs-xtce` |
| socat | `test/expect-man/rlogin`, which runs a shell on a pseudo-terminal for the script to log in to | Debian/Ubuntu: `apt install socat`; Fedora: `dnf install socat` |
| podman (or Docker) | `make rpm-fedora`, `make deb-ubuntu` and `make wheel-manylinux`, which fetch the Fedora, Ubuntu and maturin images the first time; podman also for `test/two-hosts`, where AppArmor refuses unprivileged user namespaces, as on Ubuntu | Ubuntu: `apt install podman`; Fedora: `dnf install podman`; or <https://podman.io> |

Table: The tools building needs

LALRPOP, which generates the parser, is a Cargo build dependency and is
fetched by `cargo`.

### Making the documentation

These HTML pages are made by `make html` from the man pages,
[expectb-cmd/docs/expectb.1](expectb-cmd/docs/expectb.1) and
[libexpectb/docs/libexpectb.3](libexpectb/docs/libexpectb.3), which are the
source to edit. The script syntax in `expectb(1)` is made from the parser's
grammar by `make grammar`.

This README is also made into [README.html](README.html). To
have the generated HTML pages rebuilt and committed whenever this README or
a submodule is committed, run `make -C docs install-hooks` once.

## License

Licensed under either of the Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/vomlehn/expectb/blob/main/LICENSE-APACHE)
or <http://www.apache.org/licenses/LICENSE-2.0>) or the MIT license
([LICENSE-MIT](https://github.com/vomlehn/expectb/blob/main/LICENSE-MIT) or <http://opensource.org/licenses/MIT>), at your
option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

## Deliverables

None is published yet: the crates are `publish = false`, as expectb is
used from its checkout, and PyPI publication of the Python package is
pending.

- **crates.io:**
  - `libexpectb`, the Rust library that parses and runs expectb scripts,
    XTCE included (not yet published). Needs:
    - a Rust toolchain: [rustup](https://rustup.rs) or the system; not
      supplied.
    - `tcsxtce-parse`, tcs-xtce's XTCE reader and run-time codec:
      crates.io; Cargo fetches it.
    - `tcscrc`, CRC software, a Rust library with C/C++ and Python
      bridges, whose catalogue gives the CRC presets:
      [tcscrc](https://github.com/vomlehn/tcscrc), from crates.io; Cargo
      fetches it.
    - `dns-lookup`, `lalrpop-util`, `libc`, `nix`, `num-traits`,
      `termios` and `thiserror`, and `lalrpop` to build: crates.io; Cargo
      fetches them.
  - `expectb`, the `expectb` command, the only package with an executable
    (not yet published). Needs:
    - a Rust toolchain: [rustup](https://rustup.rs) or the system; not
      supplied.
    - `libexpectb`, the same version: this checkout; Cargo builds it.
    - `tcsxtce-parse`, for libexpectb: crates.io; Cargo fetches it.
    - `clap`, `dns-lookup`, `libc`, `nix` and `thiserror`: crates.io; Cargo
      fetches them.
- **rpm:**
  - `libexpectb`, the C and C++ library's shared library,
    `libexpectb.so.0.1` (not yet published). Needs:
    - the C library: the distribution; installed with it.
    - `setup`, for `/etc/protocols`: the distribution; installed with it.
  - `libexpectb-devel`, for building with it: the header `expectb.h`, the
    link `libexpectb.so`, `expectb.pc` and libexpectb(3) (not yet
    published). Needs:
    - `libexpectb`, the same version: built with it; installed with it.
  - `libexpectb-static`, the static library, `libexpectb.a` (not yet
    published). Needs:
    - `libexpectb-devel`, the same version: built with it; installed with
      it.
- **deb:**
  - `libexpectb0.1`, the C and C++ library's shared library,
    `libexpectb.so.0.1` (not yet published). Needs:
    - the C library, `libc6`: the distribution; installed with it.
    - `netbase`, for `/etc/protocols`: the distribution; installed with
      it.
  - `libexpectb-dev`, for building with it: the header `expectb.h`, the
    link `libexpectb.so`, the static library `libexpectb.a`, `expectb.pc`
    and libexpectb(3) (not yet published). Needs:
    - `libexpectb0.1`, the same version: built with it; installed with it.
- **PyPI:**
  - `expectb`, Python's interface to libexpectb, the `expectb` package,
    with no executable (PyPI publication pending). Needs:
    - Python 3.10 or later: the system; not supplied.
    - to build from source, a Rust toolchain: [rustup](https://rustup.rs)
      or the system; not supplied.
    - to build from source, maturin: PyPI; pip fetches it.
    - to build from source, `libexpectb`, the same version: this checkout;
      Cargo builds it.
    - to build from source, `pyo3` and `nix`: crates.io; Cargo fetches
      them.
    - to build from source, `tcsxtce-parse`, for libexpectb: crates.io;
      Cargo fetches it.

## See also

- [Getting started](docs/getting-started.html) and
  [Troubleshooting](docs/troubleshooting.html).
- [The documentation index](docs/index.html): the manual pages, design
  documents and implementation notes.
- [expectb(1)](docs/expectb.1.html), the command, and
  [libexpectb(3)](docs/libexpectb.3.html), the library.
- The package pages, as crates.io and PyPI would show them:
  [expectb](docs/packages/expectb.html) and
  [libexpectb](docs/packages/libexpectb.html) (crates) and
  [expectb](docs/packages/expectb-python.html) (PyPI).
- [The tests](test/README.html): what each test runs, and how.
- [tcs-xtce](https://vomlehn.github.io/tcs-xtce/): the XTCE library whose
  run-time codec expectb uses to read XTCE.
