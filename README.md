# expectb
A send/expect utility for testing communication protocols, conceptually like
UNIX/Linux expect(1): the `expectb` command, in `expectb-cmd`, and the library
it is built on, `libexpectb`.

## Documentation

[The expectb documentation](docs/index.html), including the syntax of
expectb scripts, is built from [docs/index.rst](docs/index.rst) by
`make html`. The man pages, `expectb(1)` and `libexpectb(3)`, are in
`expectb-cmd/doc` and `libexpectb/doc`.

To have `docs/index.html` rebuilt and committed whenever `docs/index.rst`
or the script grammar is committed, run `make -C docs install-hooks` once.

## Required tools

Keep this list up to date when a build step needs something new.

| Tool | Used for | Where to get it |
|---|---|---|
| Rust, stable channel, with `cargo` and `rustfmt` | building, testing and formatting | <https://rustup.rs>; `rustup component add rustfmt` |
| tcs-helpers | `make test` checks the Rust is the newest stable | clone <https://github.com/vomlehn/tcs-helpers> beside this repository, or set `TCS_HELPERS` |
| git | submodules and the pre-commit hook | your distribution, or <https://git-scm.com> |
| GNU make | all the build targets | your distribution (Debian/Ubuntu: `apt install make`) |
| Python 3 | `make grammar`, which runs `docs/lalrpop2bnf.py` | your distribution, or <https://www.python.org> |
| docutils (`rst2html5`) | `make html` | Debian/Ubuntu: `apt install python3-docutils`; elsewhere `pip install docutils` |
| gzip and man | `make doc`, the man pages | your distribution (Debian/Ubuntu: `apt install gzip man-db`) |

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
