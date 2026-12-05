# make test runs every test. To run only some of expectb's own, name them,
# as in make test TESTS=test_send_text_string_execute, or uncomment them:
#TESTS += test_send_text_string
#TESTS += test_send_hex_string
#TESTS += test_expect_text_string
#TESTS += test_expect_hex_string
#TESTS += test_send_text_string_execute
TESTS ?=

TEST_JOBS = --jobs 1
#TEST_JOBS =

TEST_OPTS = $(TEST_JOBS) $(TESTS)

# Each test's output is shown as it runs only when some are named
TEST_BIN_OPTS = $(if $(strip $(TESTS)),-- --nocapture)

# tcs-xtce, checked out beside this, which test/ping and test/ping-xtce
# build against until what they need is on crates.io
TCS_XTCE = ../tcs-xtce/rust

all: test

.PHONY: test
test:	.submodule-inited rust-current
	if [ -t 1 ]; then clear; fi
	cargo test -p expectb $(TEST_OPTS) $(TEST_BIN_OPTS)
	cargo test -p libexpectb
	cargo test -p expectb-ftp
	$(MAKE) test-bindings
	$(MAKE) test-ping
	$(MAKE) test-examples

# test/ping and test/ping-xtce, with test/ping-common, the code they
# share, which build on their own, against the tcs-xtce checked out
# beside this; skipped without one
.PHONY: test-ping
test-ping:
	@if [ -d $(TCS_XTCE) ]; then \
	    cargo test --manifest-path test/ping-common/Cargo.toml && \
	    cargo test --manifest-path test/ping/Cargo.toml && \
	    cargo test --manifest-path test/ping-xtce/Cargo.toml; \
	else \
	    echo "test-ping: skipped, as there is no tcs-xtce at $(TCS_XTCE)"; \
	fi

# The tests of the examples, test/bin/run-tests. The socket tests start
# local responders, and the http tests need the Internet
.PHONY: test-examples
test-examples:
	test/bin/run-tests

# libexpectb from C and C++, through the one header, and from Python
.PHONY: test-bindings
test-bindings: .submodule-inited
	$(MAKE) -C libexpectb/capi test
	libexpectb/python/run-tests

.PHONY: doc
doc:	doc-expectb-cmd doc-libexpectb

# The terse script syntax in expectb(1), from the LALRPOP grammar
.PHONY: grammar
grammar: .submodule-inited
	$(MAKE) -C docs grammar

# The HTML man pages, docs/index.html and docs/libexpectb.3.html
.PHONY: html
html: .submodule-inited
	$(MAKE) -C docs html

# Installation packages in target/packages: a .deb for Ubuntu, an .rpm
# for Fedora, or both; rpm-fedora and deb-ubuntu build them in Fedora
# and Ubuntu containers; wheel-manylinux builds the Python package's
# wheel in a manylinux container
.PHONY: packages deb rpm rpm-fedora deb-ubuntu wheel-manylinux
packages: .submodule-inited
	$(MAKE) -C packaging all

deb rpm rpm-fedora deb-ubuntu wheel-manylinux: .submodule-inited
	$(MAKE) -C packaging $@

.PHONY: doc-expectb-cmd
doc-expectb-cmd: .submodule-inited
	mkdir -p man
	cd expectb-cmd/docs && $(MAKE) MANPATH=$(PWD)/man

.PHONY: doc-libexpectb
doc-libexpectb: .submodule-inited
	mkdir -p man
	cd libexpectb/docs && $(MAKE) MANPATH=$(PWD)/man

.PHONY:	submodule-init
submodule-init: .submodule-inited

.PHONY: submodule-deinit
submodule-deinit:
	git submodule deinit --all

.submodule-inited:
	git submodule update --init --recursive
	echo "This file is created by the .submodule-inited Make file" >$@

# Fail where the Rust this would be built with is not the newest stable:
# rust-toolchain.toml keeps the build on the stable channel, and
# tools/rust-current notices a newer release. It warns and passes where
# rustup can't ask, as with no network.
.PHONY: rust-current
rust-current:
	tools/rust-current

.PHONY: clean
clean:
	cargo clean
	rm -rf man
