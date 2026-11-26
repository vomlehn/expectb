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

# Where the tcs-helpers checkout is, beside this repository's unless
# said, and the oldest version this needs.
TCS_HELPERS ?= $(abspath $(CURDIR)/../tcs-helpers)
TCS_HELPERS_REQUIRED := 0.12.0

all: test

.PHONY: test
test:	.submodule-inited rust-current
	clear && cargo test -p expectb-all $(TEST_OPTS) $(TEST_BIN_OPTS)

.PHONY: doc
doc:	doc-expectb-cmd doc-libexpectb

# The terse script syntax, docs/grammar.txt, from the LALRPOP grammar
.PHONY: grammar
grammar: .submodule-inited
	$(MAKE) -C docs grammar

# The HTML documentation, docs/index.html
.PHONY: html
html: .submodule-inited
	$(MAKE) -C docs html

.PHONY: doc-expectb-cmd
doc-expectb-cmd: .submodule-inited
	mkdir -p man
	cd expectb-cmd/doc && $(MAKE) MANPATH=$(PWD)/man

.PHONY: doc-libexpectb
doc-libexpectb: .submodule-inited
	mkdir -p man
	cd libexpectb/doc && $(MAKE) MANPATH=$(PWD)/man

.PHONY:	submodule-init
submodule-init: .submodule-inited

.PHONY: submodule-deinit
submodule-deinit:
	git submodule deinit --all

.submodule-inited:
	git submodule update --init --recursive
	echo "This file is created by the .submodule-inited Make file" >$@

# Stop, saying what to do, unless the tcs-helpers checkout is there and
# at least TCS_HELPERS_REQUIRED.
.PHONY: tcs-helpers
tcs-helpers:
	@if [ ! -x "$(TCS_HELPERS)/bin/tcs-helpers" ]; then \
		echo "No tcs-helpers checkout at $(TCS_HELPERS): clone" \
			"https://github.com/vomlehn/tcs-helpers beside this" \
			"repository, or set TCS_HELPERS to where it is." >&2; \
		exit 1; \
	fi
	@"$(TCS_HELPERS)/bin/tcs-helpers" --require $(TCS_HELPERS_REQUIRED)

# Fail where the Rust this would be built with is not the newest stable:
# see "The newest stable Rust" in tcs-helpers' README. rust-toolchain.toml
# keeps the build on the stable channel; this notices a newer release.
.PHONY: rust-current
rust-current: tcs-helpers
	"$(TCS_HELPERS)/bin/rust-current"

.PHONY: clean
clean:
	cargo clean
	rm -rf man
