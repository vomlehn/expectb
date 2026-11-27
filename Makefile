#TESTS += test_send_text_string
#TESTS += test_send_hex_string
#TESTS += test_expect_text_string
#TESTS += test_expect_hex_string
TESTS += test_send_text_string_execute
#TESTS =

TEST_JOBS = --jobs 1
#TEST_JOBS =

TEST_OPTS = $(TEST_JOBS) $(TESTS)

TEST_BIN_OPTS = -- --nocapture
#TEST_BIN_OPTS =

all: test

.PHONY: test
test:	.submodule-inited rust-current
	clear && cargo test -p expectb-all $(TEST_OPTS) $(TEST_BIN_OPTS)
	cargo test -p libexpectb
	$(MAKE) test-bindings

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
# and Ubuntu containers
.PHONY: packages deb rpm rpm-fedora deb-ubuntu
packages: .submodule-inited
	$(MAKE) -C packaging all

deb rpm rpm-fedora deb-ubuntu: .submodule-inited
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
