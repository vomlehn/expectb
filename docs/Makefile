# Build the HTML versions of the expectb man pages. The tools this
# needs, and where to get them, are listed under "Required tools" in
# ../README.md.
#
# The man pages are the source. The script syntax in expectb(1) is made
# from the LALRPOP grammar by "make grammar", which rewrites only the
# block between the GENERATED SYNTAX comments in the page.
#
# ../README.html is the root README.md as HTML, made with pandoc, and
# getting-started.html and troubleshooting.html are the guides for users,
# getting-started.md and troubleshooting.md, made the same way.
#
# matching.html, allocation.html, bindings.html and expressions.html are
# the design documents, matching.md, allocation.md, bindings.md and
# expressions.md, made with pandoc.
#
# expectb.1.html, libexpectb.3.html, the design documents' HTML and
# ../README.html are checked in so the README and index.html can link to
# them. The pre-commit hook in ../.githooks rebuilds them whenever a
# submodule, a design document or these tools are committed; "make
# install-hooks" turns it on. index.html itself is written by hand.

GRAMMAR_SRC = ../libexpectb/src/parser.lalrpop
LEXER_SRC = ../libexpectb/src/lexer.rs
EXPECTB_MAN = ../expectb-cmd/docs/expectb.1
LIBEXPECTB_MAN = ../libexpectb/docs/libexpectb.3
# The head pandoc includes in each page it makes: table cells top-aligned.
PANDOC_HEAD = pandoc-head.html

# -Oman makes .Xr links into links to name.section.html. Those are pointed
# at manpages.debian.org, except for the two pages made here
MANDOC = mandoc
MANDOC_OPTS = -Thtml -Oman=%N.%S.html
FIX_LINKS = sed \
	-e 's,href="\([^"/]*\)\.\([0-9]\)\.html",href="$(MAN_SITE)/\1.\2",g' \
	-e 's,href="$(MAN_SITE)/expectb\.1",href="expectb.1.html",g' \
	-e 's,href="$(MAN_SITE)/libexpectb\.3",href="libexpectb.3.html",g'
MAN_SITE = https://manpages.debian.org

# The pages of expectb's packages, made from the READMEs that crates.io
# and PyPI would show, which are in the submodules: each package's
# README, as HTML here, as the man pages are
PACKAGE_PAGES = packages/libexpectb.html packages/expectb.html \
	packages/expectb-python.html

.PHONY: all
all: grammar html

# Put the script syntax into expectb(1)
.PHONY: grammar
grammar:
	python3 lalrpop2bnf.py --into $(GRAMMAR_SRC) $(LEXER_SRC) $(EXPECTB_MAN)

$(EXPECTB_MAN): lalrpop2bnf.py $(GRAMMAR_SRC) $(LEXER_SRC)
	python3 lalrpop2bnf.py --into $(GRAMMAR_SRC) $(LEXER_SRC) $@
	touch $@

# The HTML pages
.PHONY: html
html: getting-started.html troubleshooting.html \
	expectb.1.html libexpectb.3.html design.html matching.html \
	allocation.html bindings.html expressions.html xtce.html captures.html \
	conditions.html script-options.html parity.html procedures.html \
	interact.html varying-containers.html ../README.html \
	../test/README.html $(PACKAGE_PAGES)

packages/libexpectb.html: ../libexpectb/README.md $(PANDOC_HEAD) Makefile
	@mkdir -p packages
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="libexpectb: the crate" --output $@ $<

packages/expectb.html: ../expectb-cmd/README.md $(PANDOC_HEAD) Makefile
	@mkdir -p packages
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: the crate" --output $@ $<

packages/expectb-python.html: ../libexpectb/python/README.md \
		$(PANDOC_HEAD) Makefile
	@mkdir -p packages
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: the Python package" --output $@ $<

# Beside test/README.md, so its relative links work unchanged
../test/README.html: ../test/README.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: tests of the examples" \
		--output $@ ../test/README.md

# Beside README.md, so the README's relative links work unchanged
../README.html: ../README.md expectb-overview.svg $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle=expectb --output $@ ../README.md

# The guides for users, written in Markdown
getting-started.html: getting-started.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: getting started" --output $@ $<

troubleshooting.html: troubleshooting.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: troubleshooting" --output $@ $<

# Design documents, written in Markdown
matching.html: matching.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: matching design" --output $@ $<

allocation.html: allocation.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: allocation design" --output $@ $<

bindings.html: bindings.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: language bindings design" \
		--output $@ $<

expressions.html: expressions.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: typed variables and expressions design" \
		--output $@ $<

design.html: design.md expectb-overview.svg $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: design" --output $@ $<

parity.html: parity.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: parity with expect(1)" \
		--output $@ $<

interact.html: interact.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: interact design" \
		--output $@ $<

varying-containers.html: varying-containers.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: XTCE containers whose size varies" \
		--output $@ $<

procedures.html: procedures.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: procedures design" \
		--output $@ $<

xtce.html: xtce.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: XTCE types design" --output $@ $<

captures.html: captures.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: captures and names design" --output $@ $<

conditions.html: conditions.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: conditions and functions design" --output $@ $<

script-options.html: script-options.md $(PANDOC_HEAD) Makefile
	pandoc --from gfm --to html5 --standalone \
		--include-in-header=$(PANDOC_HEAD) \
		--metadata pagetitle="expectb: values from outside the script design" \
		--output $@ $<

expectb.1.html: $(EXPECTB_MAN) Makefile
	$(MANDOC) $(MANDOC_OPTS) $< >$@.tmp
	$(FIX_LINKS) $@.tmp >$@
	rm $@.tmp

libexpectb.3.html: $(LIBEXPECTB_MAN) Makefile
	$(MANDOC) $(MANDOC_OPTS) $< >$@.tmp
	$(FIX_LINKS) $@.tmp >$@
	rm $@.tmp

# Check the man pages for mdoc mistakes; style suggestions are shown but
# don't fail
.PHONY: lint
lint:
	$(MANDOC) -Tlint -Wstyle $(EXPECTB_MAN) $(LIBEXPECTB_MAN) || \
		$(MANDOC) -Tlint -Wwarning $(EXPECTB_MAN) $(LIBEXPECTB_MAN) \
			>/dev/null 2>&1

# Use the hooks in ../.githooks for this repository
.PHONY: install-hooks
install-hooks:
	git config core.hooksPath .githooks

.PHONY: clean
clean:
	rm -f expectb.1.html libexpectb.3.html design.html matching.html \
		allocation.html \
		bindings.html expressions.html xtce.html captures.html \
		conditions.html script-options.html parity.html procedures.html \
		interact.html varying-containers.html ../README.html *.tmp \
		../test/README.html $(PACKAGE_PAGES)
