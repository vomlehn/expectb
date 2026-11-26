# expectb
A send/expect utility for testing communication protocols, conceptually like
UNIX/Linux expect(1): the `expectb` command, in `expectb-cmd`, and the library
it is built on, `libexpectb`.

## Documentation

[The documentation index](docs/index.html) links to the manual pages and
holds the implementation notes and design documents. The manual pages are:

- [expectb(1)](docs/expectb.1.html): the `expectb` command, its options,
  I/O objects and the syntax of its scripts
- [libexpectb(3)](docs/libexpectb.3.html): the library `expectb` is built
  on

These HTML pages are made by `make html` from the man pages,
[expectb-cmd/docs/expectb.1](expectb-cmd/docs/expectb.1) and
[libexpectb/docs/libexpectb.3](libexpectb/docs/libexpectb.3), which are the
source to edit. The script syntax in `expectb(1)` is made from the parser's
grammar by `make grammar`.

This README is also made into [README.html](README.html). To
have the generated HTML pages rebuilt and committed whenever this README or
a submodule is committed, run `make -C docs install-hooks` once.

## Installation packages

`make deb` builds a `.deb` for Ubuntu (and Debian), `make rpm` an `.rpm`
for Fedora, and `make packages` both, in `target/packages`. They install
the `expectb` command, its man page, the README and the licenses. Either
can be built on either distribution, but the command is linked against
the C library of the system it is built on, so build a package on the
oldest release it should install on. The `.deb` names its maintainer
from your `git config` name and email; set `MAINTAINER` to change that.

Install one with `sudo apt install ./target/packages/expectb_*.deb` or
`sudo dnf install ./target/packages/expectb-*.rpm`.

The packages need only these tools to build; the "Required tools" table
below says more about each:

| Building | On Ubuntu | On Fedora |
|---|---|---|
| `make deb` | `sudo apt install make gzip dpkg-dev`, and Rust from <https://rustup.rs> | `sudo dnf install make gzip cargo dpkg` |
| `make rpm` | `sudo apt install make gzip rpm`, and Rust from <https://rustup.rs> | `sudo dnf install make gzip cargo rpm-build` |

`make rpm-fedora` and `make deb-ubuntu` build the `.rpm` and the `.deb`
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

## Required tools

Keep this list up to date when a build step needs something new.

| Tool | Used for | Where to get it |
|---|---|---|
| Rust, stable channel, with `cargo` and `rustfmt` | building, testing and formatting | <https://rustup.rs>; `rustup component add rustfmt`. For just building the packages, the distribution's `cargo` also works (Ubuntu: `apt install cargo`; Fedora: `dnf install cargo`) |
| git | submodules and the pre-commit hook | your distribution, or <https://git-scm.com> |
| GNU make | all the build targets | your distribution (Debian/Ubuntu: `apt install make`) |
| Python 3 | `make test`, whose `tools/rust-current` checks the Rust is the newest stable; `make grammar`, which runs `docs/lalrpop2bnf.py` | your distribution, or <https://www.python.org> |
| mandoc | `make html`, the HTML man pages | Debian/Ubuntu: `apt install mandoc`; Fedora: `dnf install mandoc`; elsewhere <https://mandoc.bsd.lv> |
| pandoc | `make html`, `README.html` from this README | Debian/Ubuntu: `apt install pandoc`; Fedora: `dnf install pandoc`; elsewhere <https://pandoc.org> |
| gzip and man | `make doc`, the man pages; gzip also for the packages | your distribution (Debian/Ubuntu: `apt install gzip man-db`) |
| dpkg-deb and dpkg-shlibdeps | `make deb` | Ubuntu: `apt install dpkg-dev`; Fedora: `dnf install dpkg` (without `dpkg-shlibdeps`, the `.deb` depends only on `libc6`) |
| rpmbuild | `make rpm` | Fedora: `dnf install rpm-build`; Ubuntu: `apt install rpm` |
| podman (or Docker) | `make rpm-fedora` and `make deb-ubuntu`, which fetch the Fedora and Ubuntu images the first time | Ubuntu: `apt install podman`; Fedora: `dnf install podman`; or <https://podman.io> |

LALRPOP, which generates the parser, is a Cargo build dependency and is
fetched by `cargo`.

## License

Licensed under either of the Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/vomlehn/expectb/blob/main/LICENSE-APACHE)
or <http://www.apache.org/licenses/LICENSE-2.0>) or the MIT license
([LICENSE-MIT](https://github.com/vomlehn/expectb/blob/main/LICENSE-MIT) or <http://opensource.org/licenses/MIT>), at your
option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
