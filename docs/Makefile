# Build the expectb HTML documentation. The tools this needs, and where
# to get them, are listed under "Required tools" in ../README.md.
#
# index.html is checked in, so the README can link to it. The pre-commit
# hook in ../.githooks rebuilds it whenever index.rst, or something the
# grammar is made from, is committed; "make install-hooks" turns it on.

GRAMMAR_SRC = ../expectb-cmd/src/parser.lalrpop
LEXER_SRC = ../expectb-cmd/src/lexer.rs

RST2HTML = rst2html5
RST2HTML_OPTS = --strict --no-datestamp --no-generator --no-source-link

.PHONY: all
all: html

# The HTML page, from index.rst and the script syntax it includes
.PHONY: html
html: index.html

index.html: index.rst grammar.txt
	$(RST2HTML) $(RST2HTML_OPTS) index.rst $@

# The terse syntax of expectb scripts, from the LALRPOP grammar
.PHONY: grammar
grammar: grammar.txt

grammar.txt: lalrpop2bnf.py $(GRAMMAR_SRC) $(LEXER_SRC)
	python3 lalrpop2bnf.py $(GRAMMAR_SRC) $(LEXER_SRC) $@

# Use the hooks in ../.githooks for this repository
.PHONY: install-hooks
install-hooks:
	git config core.hooksPath .githooks

.PHONY: clean
clean:
	rm -f index.html grammar.txt
