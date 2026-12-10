# Design: values from outside the script

Status: implemented, as expectb(1) describes. `ask_user` and
`ask_user_secret` were renamed `expect_user` and `expect_user_secret`,
after expect(1)'s commands, and `--ask-user-max` `--expect-user-max`;
then, since they use the terminal, `expect_tty` and `expect_tty_secret`,
as expect(1)'s `expect_tty`, with `--expect-tty-max`, and `send_user`
`send_tty`.

This builds on the [captures design](captures.html), which introduces
names and values, and the [conditions design](conditions.html), which
introduces functions. How these statements work, as a script writer
needs to know it, will be described in the expectb(1) man page once
they are implemented.

## Goals

1. Let a script take values that don't belong in it, such as a password,
   a user name or a device's serial number, without editing the script.
2. Work unattended. expectb is a protocol tester, often run from CI or
   cron, where nobody is at a terminal to type a password. So values
   can come from the environment.
3. When someone is at the terminal, let one statement ask them for a
   value, with echo off for a password. expectb handles the terminal
   itself, so a script never needs terminal control such as expect(1)'s
   `stty -echo`, and can't leave the terminal with echo off.
4. Let a script read and change expectb's own settings, such as the
   timeout, and read what describes the run, such as the host at the
   other end.
5. Keep simple things simple. A script that uses none of this looks
   exactly as it does now, and each value from outside takes one
   statement.
6. Catch mistakes before anything runs. An unset environment variable,
   or an unknown setting, is reported when the script is parsed, like a
   syntax error, so the script sends nothing.
7. Keep the memory a script needs known before it runs, as
   [allocation.md](allocation.html) requires.

Values come in through four statements, each giving a value that is
bound to a name, as `$reply = expect ...;` binds a match:

| Statement | Gives |
|---|---|
| `env "NAME"` | an environment variable |
| `expect_tty ["prompt"]` | a line typed at the terminal, after a prompt, which may be left out |
| `expect_tty_secret ["prompt"]` | the same, with echo off |
| `config name` | one of expectb's settings, or a value describing the run |

Table: What each statement gives

Values also come in as variables the script is started with, given on
the command line with `--var name=value` or by a program through
libexpectb's variable list. Each holds a value of the same kinds a name
the script binds itself holds, and is bound in a block around the
script's own. They are read-only: a script that assigns to one, or
binds its name again, is a syntax error. (At first the script could
change one, which `--overrides` could make a warning or an error; that
option was removed in November 2026, as a flag far from the script
changed what the script meant.) There are no positional script arguments like expect(1)'s
`argv`: the arguments after the script name name the I/O object.

## An example

The rlogin example from expect(1) reads the password from the user's
keyboard, with echo turned off. In expectb, it can come from the
environment instead, so the script runs unattended:

```
config timeout = 1;
config max_retries = none;
$password = env "RLOGIN_PASSWORD";
$host = config peer_host;
$prompt = pattern ( "%" | "#" | "$" ) " " $;

loop {
    $r = match {
        try($_) .*? "Password:" { send $password "\r"; }
        try($_) .*? "incorrect" { exit failure; }
        try($_) .*? $prompt { break; }
    }
    if $r == timeout {
        eprintln "connection to " text($host) " timed out";
        exit failure;
    }
}
```

```
RLOGIN_PASSWORD=... expectb rlogin.expectb socket:inet,stream,tcp host:513
```

Or it can ask, with `$password = expect_tty_secret "Password: ";`.

## The environment

`env` gives the value of an environment variable:

```
$home = env "HOME";
$password = env "RLOGIN_PASSWORD";
```

- **The value** is the bytes of the variable, as the process received
  them. It need not be UTF-8.
- **Its argument is a text string,** written in the script, not a
  value computed while it runs, so every variable a script reads is
  known from its text.
- **It only reads.** A script can't set or change an environment
  variable: there is nothing in expectb that would use one.
- **It is read when the script is parsed,** not when the statement
  runs. A script runs with the environment it started with, so this
  gives the same value, and an unset variable is reported before
  anything is sent.
- **An unset variable is an error,** reported when the script is
  parsed. A variable that is set but empty gives the empty value.

For passwords, the environment is better than the command line, which
other users on the system can see in ps(1).

## Config

The `config` statement sets expectb's own settings, such as the
timeout, and gives values that describe the run, such as the host at
the other end:

```
config timeout = 30;                 # a slow step ahead
config max_retries = none;
$host = config peer_host;            # read only
expect_tty_secret "password on " text($host) ": ";
```

| Setting | Can be set | Value | Starts as |
|---|---|---|---|
| `timeout` | yes | seconds, such as `2.5`, or `none` | `-t` |
| `max_retries` | yes | a whole number, or `none` | `-r` |
| `log_user` | yes | `true` to copy everything read from the I/O object to standard output as it arrives, as expect(1)'s `log_user` does, or `false` | `true`, as in expect(1) |
| `read_size` | no | bytes | `-m`, or the I/O object's default |
| `max_match_memory` | no | bytes, or `none` | `--max-match-memory` |
| `expect_tty_max` | no | bytes, or `none` | `--expect-tty-max` |
| `peer_host` | no | text: the host as given on the command line, or, for a passive socket, the address the connection came from | the I/O object |
| `peer_port` | no | a whole number | the I/O object |
| `local_host` | no | text: the address of this end | the I/O object |
| `local_port` | no | a whole number | the I/O object |

Table: The settings

- **Setting.** `config name = value;` sets a setting from that
  statement until the end of the run, or until another `config` sets it
  again. Blocks don't change that: a setting made inside a `loop`, a
  `try` or an `if` still holds after it. A script that wants a longer
  timeout for one step sets it back afterwards, reading the old value
  first:

  ```
  $was = config timeout;
  config timeout = 120;
  expect .*? "done";
  config timeout = $was;
  ```
- **Only with `config`.** Settings are changed only by the `config`
  statement. A command can't be given settings of its own.
- **Getting.** `$x = config name;` gives a setting's value now. Its
  value is a whole number or a number with a fraction, the typed values
  of [xtce.md](xtce.html#typed-values), without needing any XTCE, or
  `none`, or, for the hosts, text as bytes.
- **Settings that can't change** are the ones whose memory is allocated
  before the script runs, such as `read_size`, and the ones that
  describe the I/O object. Setting one is a parse error.
- **Checked when parsed.** An unknown setting, setting one that can't
  be set, or a value of the wrong kind is a parse error. So is
  `peer_host` with an I/O object that has no host, such as a `unix`
  socket, since the I/O object is known when the script is checked.
- **`-n`.** A script checked with `-n` doesn't run, so `config` needs
  no I/O object then, even for `peer_host`.
- **Memory.** The hosts' values are sized from the command line, or, for
  a passive socket, from the longest an address can be written, 45
  bytes for IPv6, and allocated with everything else.
- **More settings** can be added as scripts need them, each with its
  own line in the table.

The command line gives every setting its starting value, so a script
with no `config` runs as it does now.

## Asking the user

Two statements ask the person at the terminal for a value:

```
$user = expect_tty "User name: ";
$password = expect_tty_secret "Password: ";
```

- **`expect_tty`** prints its prompt, reads one line, and binds the name
  to that line without its newline. What the user types is echoed as
  usual.
- **`expect_tty_secret`** does the same with echo turned off, then prints
  a newline, since the user's Enter wasn't echoed. That is all it does
  differently: its value is an ordinary value, shown like any other in
  `-v` and `-d` traces and in error messages, as in expect(1), which
  turns echo off with `stty -echo` and hides nothing else.
- **They are statements,** like `expect`: asking waits, happens at one
  point in the script, and can fail, and its value is kept by binding it
  to a name, as with `$reply = expect ...;`. They aren't functions,
  which are called with `call`; their names are keywords, so no
  function can be given either name.
- **The terminal.** The prompt goes to `/dev/tty` and the line is read
  from it, so redirecting the script's standard input or output doesn't
  affect it. expectb puts the terminal back as it was on every way out:
  when the line is read, on an error, on `exit`, and on SIGINT, SIGTERM
  and SIGHUP. A script can't leave the terminal with echo off.
- **No terminal.** If there is no `/dev/tty`, as under cron or in CI,
  the statement fails with an error that suggests the environment, with
  `env`, instead.
- **No timeout.** `-t` doesn't apply, since the statement is waiting
  for a person, not for the I/O object.
- **The prompt** follows the rules for `print` strings: a lone `{`, `}`
  or `%` isn't allowed. Names and text written next to each other are
  joined, and `text()` prints a value as text, as in `print`.
- **End of input.** If the user ends the input, with Ctrl-D at the
  start of a line, the statement fails, as `expect` does at end of
  input.

## Memory

Every value from `env` is known before the script
runs. So its size is known when the memory for the script is worked
out, its storage is allocated with everything else, and running the
script allocates nothing for it. Long values count against
`--max-match-memory` when they are used in patterns, the same way
literals do.

A line read by `expect_tty` or `expect_tty_secret` isn't known until the
statement runs. By default it may be any length, as `expect_tty` reads
a line of any length in expect(1):

- **With no maximum,** the line's storage starts small and grows as the
  line is read, so it is memory allocated while the script runs, as for
  a capture with `max unbounded` in
  [captures.md](captures.html#captures-of-a-pattern-with-no-longest-match). Under
  `--mem-alloc=parsing-only`, a script that asks is refused before it
  runs, giving the line of the first ask, and the error suggests
  `--expect-tty-max`.
- **`--expect-tty-max=n`** sets the longest line `expect_tty` and
  `expect_tty_secret` take, in bytes, with `K` and `M` suffixes as for
  `--max-match-memory`. `--expect-tty-max=none` gives no maximum, the
  same as leaving the option out, as `-t none` and `-r none` do for
  their limits. The storage is then allocated with everything
  else, so asking allocates nothing while the script runs, and the
  script can run under `parsing-only`. A longer line is an error, given
  when it is read, with the line of the ask and the maximum.
- **In the library,** the maximum is an `Option`, with `None` for no
  maximum.

## Lexing and parsing

`expect_tty`, `expect_tty_secret`, `env`, `config` and `none` become
keywords. Each of the first four starts a statement whose value
is bound with `$name =`; `config` also starts a statement of its own,
`config name = value;`.

## XTCE

- **No new namespace.** These statements bind ordinary script names,
  which are bare. Every name in `${...}` is an XTCE name, so none of
  them can be an XTCE parameter.
- **Typed values.** For now these values are bytes, apart from the
  numbers `config` gives. When XTCE's types arrive, `env` could take a
  type, so that a variable holding `16` can be read as a number.
  Nothing here rules that out.

## Settled in review

- Values come from outside the script through statements: `env`, which
  only reads, `expect_tty` and `expect_tty_secret`, and `config`, which
  also sets expectb's own settings. A setting lasts until the end of
  the run, or until it is set again.
- There are no script options: no `option` declarations and no `--set`
  on the command line.
- `env` of an unset variable is an error, reported when the script is
  parsed.
- A line read by `expect_tty` or `expect_tty_secret` is at most 2000
  bytes, so its storage is allocated before the script runs.
  `--expect-tty-max=n` sets another maximum, and `--expect-tty-max=none`
  none, which allocates while the script runs. (No maximum was the
  default at first.)
- `expect_tty` and `expect_tty_secret` read `/dev/tty`, not standard input.
  Neither takes a pattern: what was typed is checked, if at all, with
  `if` or `match` over the value.
- Settings are changed only by the `config` statement. A command can't
  be given settings of its own.
- Nothing is kept secret, as in expect(1): `expect_tty_secret` only turns
  echo off while the line is typed, and its value, like one from `env`,
  is shown wherever expectb shows values. There is no `env_secret` and
  no `secret` marker.
