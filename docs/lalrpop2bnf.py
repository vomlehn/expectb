#!/usr/bin/env python3
"""Turn a LALRPOP grammar into a terse EBNF summary of its syntax.

The action code, types, bindings and location markers are dropped, rules
that only rename or wrap another rule are folded into where they are used,
and alternatives that differ in a single place are merged, so what is left
is the syntax a script writer needs and nothing else.

With --into, OUTPUT is an mdoc man page, and the syntax replaces what is
between its BEGIN GENERATED SYNTAX and END GENERATED SYNTAX comment lines,
as a literal display. The page is only written if that changes it.

Usage: lalrpop2bnf.py [--into] GRAMMAR.lalrpop LEXER.rs OUTPUT
"""

import re
import sys

# Spellings of the punctuation tokens, which the lexer recognizes one
# character at a time and so has no table of
PUNCTUATION = {
	"Bar":			"|",
	"Colon":		":",
	"Comma":		",",
	"Dash":			"-",
	"Dollar":		"$",
	"Dot":			".",
	"Caret":		"^",
	"EqEq":			"==",
	"Equals":		"=",
	"NotEq":		"!=",
	"LBrace":		"{",
	"LParen":		"(",
	"Plus":			"+",
	"PlusLazy":		"+?",
	"Question":		"?",
	"QuestionLazy":		"??",
	"RBrace":		"}",
	"RepeatOpen":		"{(",
	"RBracket":		"]",
	"RParen":		")",
	"Semicolon":		";",
	"Star":			"*",
	"StarLazy":		"*?",
	"Amp":			"&",
	"AmpEq":			"&=",
	"AndAnd":			"&&",
	"Bang":			"!",
	"BarEq":			"|=",
	"CaretEq":		"^=",
	"DotDot":			"..",
	"DotDotEq":		"..=",
	"Ge":			">=",
	"Gt":			">",
	"LBracket":		"[",
	"Le":			"<=",
	"Lt":			"<",
	"MinusEq":		"-=",
	"Arrow":		"->",
	"OrOr":			"||",
	"Percent":		"%",
	"PercentEq":		"%=",
	"PlusEq":			"+=",
	"Shl":			"<<",
	"ShlEq":			"<<=",
	"Shr":			">>",
	"ShrEq":			">>=",
	"Slash":			"/",
	"SlashEq":		"/=",
	"StarEq":			"*=",
}

# Names and succinct descriptions of the tokens that have no fixed
# spelling, in the order they are described
LEXICAL = {
	"TextString":	("string", "'\"' ( char | \"\\r\" | \"\\n\" | "
			 "\"\\\\\" )* '\"'"),
	"Digits":	("digits", "a byte in the string's base: up to ff in hex, "
			 "255 in dec or 11111111 in bin"),
	"Float":	("number", "decimal number, such as 2, 1_000, 0.5 or 1e-3"),
	"Repeat":	("repeat", '"{" n [ "," [ m ] ] "}", with no spaces'),
	"RepeatLazy":	("lazy-repeat", 'repeat "?", with no space'),
	"Integer":	("based-number", '"0x" followed by hex digits, or "0b" by '
			 'binary ones, with _ allowed between them'),
	"Id":		("word", "letter or _ followed by letters, digits and _"),
	"Name":		("name", '"$" followed by a letter or _, then letters, '
			 'digits and _'),
	"XtceName":	("xtce-name", '"${" followed by an XTCE path, then "}", '
			 'on one line'),
	"XtceTypePath":	("xtce-type-path", '"/" word ( "/" word )*, with no '
			 'spaces, after "as"'),
}

# White space or a // comment
SPACE_RE = re.compile(r"(\s+|//[^\n]*)")
# An identifier
NAME_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
# A Rust string literal
STRING_RE = re.compile(r'"(\\.|[^"\\])*"', re.S)
# A Rust character literal, but not a lifetime
CHAR_RE = re.compile(r"'(\\.[^']*|[^'\\])'")
# A token in the extern block, giving its name
EXTERN_TOKEN_RE = re.compile(r"(\w+)\s*=>\s*Tok::")
# A keyword in the lexer, giving its spelling and token name
KEYWORD_RE = re.compile(r'"(\w+)"\s*=>\s*Tok::(\w+)')


class GrammarError(Exception):
	"""The grammar file has something this script can't read."""


class Cursor:
	"""A position in the text of a grammar file.

	Attributes:
		text: The whole text being read.
		pos:  Offset of the next character to read.
	"""

	def __init__(self, text):
		"""Start reading at the beginning of a text.

		Args:
			text: The text to read.
		"""
		self.text = text
		self.pos = 0

	def skip_space(self):
		"""Move past white space and // comments."""
		while True:
			m = SPACE_RE.match(self.text, self.pos)
			if not m:
				return
			self.pos = m.end()

	def peek(self, s):
		"""Tell whether the next text, after white space, is s.

		Args:
			s: The text to look for.

		Returns:
			True if the text at the cursor starts with s.
		"""
		self.skip_space()
		return self.text.startswith(s, self.pos)

	def take(self, s):
		"""Move past s if it is next.

		Args:
			s: The text to move past.

		Returns:
			True if s was next and has been moved past.
		"""
		if self.peek(s):
			self.pos += len(s)
			return True
		return False

	def expect(self, s):
		"""Move past s, which must be next.

		Args:
			s: The text to move past.

		Raises:
			GrammarError: s is not next.
		"""
		if not self.take(s):
			raise self.error(f"expected {s!r}")

	def name(self):
		"""Read an identifier.

		Returns:
			The identifier, or None if one isn't next.
		"""
		self.skip_space()
		m = NAME_RE.match(self.text, self.pos)
		if not m:
			return None
		self.pos = m.end()
		return m.group()

	def skip_code(self, stops):
		"""Move past Rust code up to a character in stops that is not
		nested in brackets, strings or character literals.

		Args:
			stops: Characters that end the code at nesting depth
			       zero.
		"""
		depth = 0
		text = self.text
		while self.pos < len(text):
			c = text[self.pos]
			if depth == 0 and c in stops:
				return
			if c in "([{":
				depth += 1
			elif c in ")]}":
				depth -= 1
			elif c == '"':
				m = STRING_RE.match(text, self.pos)
				self.pos = m.end()
				continue
			elif c == "'":
				m = CHAR_RE.match(text, self.pos)
				if m:
					self.pos = m.end()
					continue
			elif text.startswith("//", self.pos):
				self.pos = text.index("\n", self.pos)
				continue
			self.pos += 1
		raise self.error("unterminated code")

	def error(self, message):
		"""Make an error naming the line the cursor is on.

		Args:
			message: What is wrong.

		Returns:
			The error, for the caller to raise.
		"""
		line = self.text.count("\n", 0, self.pos) + 1
		return GrammarError(f"line {line}: {message}")


# Expressions are tuples whose first element says what they are:
#   ("sym", name)          a terminal or nonterminal
#   ("seq", [expr, ...])   the expressions in order
#   ("alt", [expr, ...])   one of the expressions
#   ("rep", expr, op)      expr repeated, op being "*", "+" or "?"
EMPTY = ("seq", [])


def parse_atom(cur):
	"""Read one symbol of a rule's pattern, with any repetition after it.

	Args:
		cur: Cursor at the symbol.

	Returns:
		The expression read, or None for a location marker or when no
		symbol is next.
	"""
	if cur.take("@L") or cur.take("@R"):
		return None
	if cur.take("("):
		expr = parse_seq(cur, ")")
		cur.expect(")")
	elif cur.take("<"):
		save = cur.pos
		binding = cur.name()
		if not (binding and cur.take(":")):
			cur.pos = save
		expr = parse_seq(cur, ">")
		cur.expect(">")
	else:
		name = cur.name()
		if name is None:
			return None
		expr = ("sym", name)
	while True:
		for op in "*+?":
			if cur.take(op):
				expr = ("rep", expr, op)
				break
		else:
			return expr


def parse_seq(cur, close):
	"""Read symbols up to the end of a pattern.

	Args:
		cur:   Cursor at the first symbol.
		close: The text that ends the pattern besides "=>" and ",".

	Returns:
		The symbols as an expression.
	"""
	items = []
	while not (cur.peek(close) or cur.peek("=>") or cur.peek(",")
		   or cur.peek("}") or cur.peek(";")):
		start = cur.pos
		expr = parse_atom(cur)
		if cur.pos == start:
			raise cur.error("unexpected text in pattern")
		if expr is not None:
			items.append(expr)
	return simplify(("seq", items))


def parse_alternative(cur):
	"""Read one alternative of a rule and move past its action code.

	Args:
		cur: Cursor at the alternative.

	Returns:
		The alternative's pattern.
	"""
	pattern = parse_seq(cur, "}")
	if cur.take("=>"):
		cur.take("?")
		cur.take("@L")
		cur.take("@R")
		cur.skip_space()
		cur.skip_code(",};")
	return pattern


def parse_grammar(text):
	"""Read the rules of a LALRPOP grammar.

	Args:
		text: The text of the grammar file.

	Returns:
		A tuple of the rules, a dictionary from rule name to a list of
		alternatives in file order, the name of the first public rule,
		and the set of terminal names from the extern block.

	Raises:
		GrammarError: The grammar can't be read.
	"""
	cur = Cursor(text)
	rules = {}
	start = None
	terminals = set()
	while True:
		cur.skip_space()
		if cur.pos >= len(text):
			break
		if cur.take("#["):
			cur.skip_code("]")
			cur.expect("]")
		elif cur.take("use") or cur.take("grammar"):
			cur.skip_code(";")
			cur.expect(";")
		elif cur.take("extern"):
			body_start = cur.pos
			cur.expect("{")
			cur.skip_code("}")
			cur.expect("}")
			body = text[body_start:cur.pos]
			terminals |= set(EXTERN_TOKEN_RE.findall(body))
		else:
			public = cur.take("pub")
			name = cur.name()
			if name is None:
				raise cur.error("expected a rule")
			cur.expect(":")
			cur.skip_code("=")
			cur.expect("=")
			alts = []
			if cur.take("{"):
				while not cur.take("}"):
					alts.append(parse_alternative(cur))
					cur.take(",")
			else:
				alts.append(parse_alternative(cur))
				cur.expect(";")
			rules[name] = alts
			if public and start is None:
				start = name
	if start is None:
		raise GrammarError("no public rule to start from")
	return rules, start, terminals


def simplify(expr):
	"""Flatten nested sequences and choices and unwrap ones of one item.

	Args:
		expr: The expression to simplify.

	Returns:
		The simplified expression.
	"""
	kind = expr[0]
	if kind == "rep":
		return ("rep", simplify(expr[1]), expr[2])
	if kind == "sym":
		return expr
	items = []
	for item in map(simplify, expr[1]):
		if item[0] == kind:
			items.extend(item[1])
		else:
			items.append(item)
	if len(items) == 1:
		return items[0]
	return (kind, items)


def substitute(expr, name, replacement):
	"""Replace every use of a rule in an expression.

	Args:
		expr:        The expression to change.
		name:        The rule to replace.
		replacement: What to put in its place.

	Returns:
		The changed expression.
	"""
	kind = expr[0]
	if kind == "sym":
		return replacement if expr[1] == name else expr
	if kind == "rep":
		return ("rep", substitute(expr[1], name, replacement), expr[2])
	return (kind, [substitute(e, name, replacement) for e in expr[1]])


def count_uses(expr, name):
	"""Count the uses of a rule in an expression.

	Args:
		expr: The expression to search.
		name: The rule to count.

	Returns:
		The number of uses.
	"""
	kind = expr[0]
	if kind == "sym":
		return 1 if expr[1] == name else 0
	if kind == "rep":
		return count_uses(expr[1], name)
	return sum(count_uses(e, name) for e in expr[1])


def items(expr):
	"""List the expressions of a sequence, or the one that isn't one.

	Args:
		expr: The expression.

	Returns:
		The list of expressions in order.
	"""
	return expr[1] if expr[0] == "seq" else [expr]


def merge_pair(a, b):
	"""Merge two alternatives that differ in a single place.

	Args:
		a: The first alternative.
		b: The second alternative.

	Returns:
		One expression matching both, or None if they differ in more
		than one place.
	"""
	x, y = items(a), items(b)
	if len(x) > len(y):
		x, y = y, x
	head = 0
	while head < len(x) and x[head] == y[head]:
		head += 1
	tail = 0
	while (tail < len(x) - head
	       and x[len(x) - 1 - tail] == y[len(y) - 1 - tail]):
		tail += 1
	mid_x = x[head:len(x) - tail]
	mid_y = y[head:len(y) - tail]
	if not mid_x and mid_y:
		middle = [("rep", simplify(("seq", mid_y)), "?")]
	elif (len(mid_x) == 1 and len(mid_y) == 1
	      and all(e[0] in ("sym", "alt") for e in mid_x + mid_y)):
		middle = [simplify(("alt", mid_x + mid_y))]
	else:
		return None
	return simplify(("seq", x[:head] + middle + x[len(x) - tail:]))


def merge_alternatives(alts):
	"""Merge alternatives pairwise while any differ in a single place.

	Args:
		alts: The alternatives of a rule.

	Returns:
		The merged alternatives.
	"""
	alts = list(alts)
	merged = True
	while merged:
		merged = False
		for i in range(len(alts)):
			for j in range(i + 1, len(alts)):
				m = merge_pair(alts[i], alts[j])
				if m is not None:
					alts[i] = m
					del alts[j]
					merged = True
					break
			if merged:
				break
	return alts


def fold(rules, start, terminals):
	"""Fold rules into where they are used and merge alternatives.

	A rule is folded in when it has one alternative of one item, such as
	"Commands = Command*"; when it is used just once, as a whole
	alternative or anywhere outside a repetition; or when it is used
	just once and each of its alternatives is a single terminal.

	Args:
		rules:     Rule name to list of alternatives; changed in place.
		start:     The rule the grammar starts from, never folded.
		terminals: Names of the terminals.
	"""
	changed = True
	while changed:
		changed = False
		for name in list(rules):
			if name == start:
				continue
			alts = rules[name]
			others = [(n, a) for n in rules if n != name
				  for a in rules[n]]
			uses = sum(count_uses(a, name) for _, a in others)
			whole = [(n, i) for n in rules if n != name
				 for i, a in enumerate(rules[n])
				 if a == ("sym", name)]
			if len(alts) == 1 and len(items(alts[0])) == 1:
				replacement = alts[0]
			elif uses == 1 and whole:
				owner, index = whole[0]
				rules[owner][index:index + 1] = alts
				del rules[name]
				changed = True
				continue
			elif uses == 1 and (len(alts) == 1 or
					    all_terminals(alts, terminals)):
				if (len(alts) == 1
				    and in_repetition(rules, name)):
					continue
				replacement = simplify(("alt", alts))
			else:
				continue
			for n in rules:
				rules[n] = [simplify(substitute(a, name,
								replacement))
					    for a in rules[n]]
			del rules[name]
			changed = True
	for name in rules:
		rules[name] = merge_alternatives(rules[name])


def all_terminals(alts, terminals):
	"""Tell whether every alternative is a single terminal.

	Args:
		alts:      The alternatives of a rule.
		terminals: Names of the terminals.

	Returns:
		True if each alternative is one terminal.
	"""
	return all(a[0] == "sym" and a[1] in terminals for a in alts)


def in_repetition(rules, name):
	"""Tell whether a rule is used inside a repetition.

	Args:
		rules: Rule name to list of alternatives.
		name:  The rule to look for.

	Returns:
		True if any use of the rule is repeated.
	"""
	def search(expr, repeated):
		kind = expr[0]
		if kind == "sym":
			return repeated and expr[1] == name
		if kind == "rep":
			return search(expr[1], True)
		return any(search(e, repeated) for e in expr[1])
	return any(search(a, False) for alts in rules.values() for a in alts)


def kebab(name):
	"""Turn a CamelCase rule name into a kebab-case one.

	Args:
		name: The rule name.

	Returns:
		The name in lower case, words joined by hyphens.
	"""
	return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "-", name).lower()


def render(expr, spell, top=True):
	"""Write an expression in EBNF.

	Args:
		expr:  The expression.
		spell: Maps a terminal name to how it is written.
		top:   True if this is a whole alternative, so a choice
		       needn't be in parentheses.

	Returns:
		The EBNF text.
	"""
	kind = expr[0]
	if kind == "sym":
		return spell.get(expr[1], kebab(expr[1]))
	if kind == "seq":
		return " ".join(render(e, spell, False) for e in expr[1])
	if kind == "alt":
		text = " | ".join(render(e, spell, False) for e in expr[1])
		return text if top else f"( {text} )"
	inner, op = expr[1], expr[2]
	if op == "?":
		return f"[ {render(inner, spell)} ]"
	text = render(inner, spell, False)
	if inner[0] == "seq":
		text = f"( {text} )"
	return text + op


def used_terminals(rules):
	"""Find the symbols used in the rules.

	Args:
		rules: Rule name to list of alternatives.

	Returns:
		The set of symbol names used.
	"""
	found = set()

	def search(expr):
		if expr[0] == "sym":
			found.add(expr[1])
		elif expr[0] == "rep":
			search(expr[1])
		else:
			for e in expr[1]:
				search(e)
	for alts in rules.values():
		for a in alts:
			search(a)
	return found


def bnf(grammar_text, lexer_text):
	"""Make the terse EBNF of a grammar.

	Args:
		grammar_text: The text of the LALRPOP grammar.
		lexer_text:   The text of the lexer, for keyword spellings.

	Returns:
		The EBNF, one rule per line, alternatives on lines of their own.

	Raises:
		GrammarError: The grammar can't be read, or uses a terminal
			      whose spelling isn't known.
	"""
	rules, start, terminals = parse_grammar(grammar_text)
	spell = {tok: f'"{word}"' for word, tok in
		 KEYWORD_RE.findall(lexer_text)}
	spell.update({tok: f'"{p}"' for tok, p in PUNCTUATION.items()})
	spell.update({tok: name for tok, (name, _) in LEXICAL.items()})
	# A byte string starts with its base, then [
	spell["BytesStart"] = '( "hex" | "dec" | "bin" ) "["'
	fold(rules, start, terminals)

	used = used_terminals(rules) & terminals
	unknown = sorted(used - spell.keys())
	if unknown:
		raise GrammarError("no spelling for " + ", ".join(unknown))

	order = [start] + [n for n in rules if n != start]
	lines = [(kebab(n), [render(a, spell) for a in rules[n]])
		 for n in order]
	lines += [(name, [desc]) for tok, (name, desc) in LEXICAL.items()
		  if tok in used]
	lines.append(("comment", ['"#" to end of line']))
	width = max(len(name) for name, _ in lines)
	out = []
	for name, alts in lines:
		out.append(f"{name:<{width}} ::= {alts[0]}")
		out += [f"{'':<{width}}   | {a}" for a in alts[1:]]
	return "\n".join(out) + "\n"


# The lines that start and end the generated block in a man page
BEGIN_MARK = '.\\" BEGIN GENERATED SYNTAX'
END_MARK = '.\\" END GENERATED SYNTAX'


def mdoc_literal(text):
	"""Make text into an mdoc literal display.

	Args:
		text: The lines to display, exactly as they should appear.

	Returns:
		The mdoc source of the display, ending in a newline.
	"""
	lines = [".Bd -literal"]
	for line in text.splitlines():
		line = line.replace("\\", "\\e")
		if line.startswith((".", "'")):
			line = "\\&" + line
		lines.append(line)
	lines.append(".Ed")
	return "\n".join(lines) + "\n"


def splice(page, block):
	"""Replace the generated block in a man page.

	Args:
		page:  The text of the man page.
		block: The mdoc source to put between the markers.

	Returns:
		The man page with the new block.

	Raises:
		GrammarError: The page doesn't have the markers, one each and
			      in order.
	"""
	lines = page.splitlines(keepends=True)
	begins = [i for i, l in enumerate(lines) if l.startswith(BEGIN_MARK)]
	ends = [i for i, l in enumerate(lines) if l.startswith(END_MARK)]
	if len(begins) != 1 or len(ends) != 1 or begins[0] > ends[0]:
		raise GrammarError(f"needs one {BEGIN_MARK!r} line and, after "
				   f"it, one {END_MARK!r} line")
	return "".join(lines[:begins[0] + 1]) + block + "".join(lines[ends[0]:])


def main(argv):
	"""Write the terse EBNF of a grammar to a file, or into a man page.

	Args:
		argv: The command line: program, an optional --into, then the
		      grammar, the lexer and the file to write.

	Returns:
		The exit status.
	"""
	args = argv[1:]
	into = bool(args) and args[0] == "--into"
	if into:
		args = args[1:]
	if len(args) != 3:
		print(__doc__.strip().split("Usage: ")[-1], file=sys.stderr)
		return 2
	grammar_path, lexer_path, out_path = args
	path = grammar_path
	try:
		with open(grammar_path) as f:
			grammar_text = f.read()
		path = lexer_path
		with open(lexer_path) as f:
			lexer_text = f.read()
		path = grammar_path
		text = bnf(grammar_text, lexer_text)
		path = out_path
		if into:
			with open(out_path) as f:
				page = f.read()
			text = splice(page, mdoc_literal(text))
			if text == page:
				return 0
		with open(out_path, "w") as f:
			f.write(text)
	except (OSError, GrammarError) as e:
		print(f"{argv[0]}: {path}: {e}", file=sys.stderr)
		return 1
	return 0


if __name__ == "__main__":
	sys.exit(main(sys.argv))
