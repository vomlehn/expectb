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

RUST_DIRS=expectb-cmd libexpectb
<<<<<<< HEAD
=======

>>>>>>> 38fda95 (Check in snapshot; probably doesn't even build.)

all: test

.PHONY: test
test:	.submodule-inited
	clear && cd expectb-cmd && cargo test $(TEST_OPTS) $(TEST_BIN_OPTS)

.PHONY: doc
doc:	doc-expectb-cmd doc-libexpectb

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

.PHONY: clean
clean:
	set -e; for dir in $(RUST_DIRS); do \
		cd $$dir && cargo clean && cd - >/dev/null; \
	done
	rm -rf man
