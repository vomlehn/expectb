# The expect(1) man page examples in expectb

Each `.expectb` script in [examples/expect-man](../../examples/expect-man)
is the expectb version of an example in the expect(1) man page (Expect
5.45); this directory holds what runs them. It starts with the expect(1) code in a
comment, says what the code does, and lists where expectb differs.

They are run the way an expect(1) script is run: from a terminal, with
the program the script talks to on a pseudo-terminal, as expect(1)'s
`spawn` would run it. expectb doesn't start programs itself, so
`run-on-pty`, which `cargo build` builds into `target/debug` beside
expectb, starts the program on a pseudo-terminal and runs expectb with
the terminal's other side as file descriptor 3, which expectb's `fd` I/O
type takes:

    run-on-pty python3 test/expect-man/responder.py send-hello log -- \
        expectb examples/expect-man/send-hello.expectb fd 3

The program is `responder.py`, which plays the program each example
talks to, or, for `rlogin`, `fake-login`. To run them all from the top
of the source tree:

    test/expect-man/expect-man

`rlogin` and `secure-telnet` ask you for a password, as their expect(1)
versions do. `cargo test --test expect_man` runs every example as a test,
typing the passwords itself at a pseudo-terminal it runs expectb on.

To run only some, give their names, as in `test/expect-man/expect-man
rlogin uart-speed`.

`rlogin` logs in to a real shell: `fake-login` asks for a password,
`secret`, then runs `sh`.
To use that shell yourself once the script has logged in, as an
expect(1) script would with `interact`, run:

    test/expect-man/expect-man --interact rlogin

and type `exit` to end. `--interact` is an expectb option: after a
script succeeds, it connects the terminal to the I/O object until the
other end closes.

| Script | expect(1) example |
|---|---|
| `send-hello` | `send "hello world\r"` |
| `login-glob` | `expect` with busy, failed, "invalid password", timeout and connected |
| `login-regexp` | the same, using `-re "failed\|invalid password"` |
| `leftover` | `expect "cd"` given `abcdefgh\n`, leaving `efgh\n` |
| `indices` | `expect -indices -re "b(b*).*(k+)"` |
| `rlogin` | the rlogin fragment using `exp_continue`, which expectb writes `expect continue` |
| `send-human` | `send -h` with two `send_human` settings |
| `secure-telnet` | `sleep 5` before sending a password that isn't prompted for |
| `uart-speed` | retrying with `\r` until a slow serial interface gives a prompt |

## Usage examples

The man page's `#!/usr/bin/expect -f` line works for expectb too, since
`#` starts a comment. With `#!/usr/bin/expectb -f` as the first line, a
script is run as `./script.expectb io-type io-args`, such as
`run-on-pty program -- ./script.expectb fd 3`.

`expect -c "strace 4" script.exp` traces the commands a script runs. In
expectb, `-v` prints each command as it is executed:
`expectb -v script.expectb socket:...`.

## Examples with no expectb version

These depend on things expectb doesn't do, because it tests one protocol
connection rather than driving programs for a user:

- The `fork` and `disconnect` examples, which run in the background and
  ask the user for a password with `expect_user`.
- `expect -i $proc2 ...` and `expect_before -info -i $proc`: expectb has
  only one I/O object.
- `expect_after` on `$user_spawn_id`, and the `interact` examples with
  patterns and actions of their own, such as `~g` or Ctrl-Z: expectb's
  `--interact` only passes everything through, as a plain `interact`
  does.
- `spawn login` and `spawn tip modem` with `interact -u`, and `overlay`:
  expectb doesn't start programs on a pseudo-terminal; something outside
  it, such as `run-on-pty`, does.
- `if {[info vars tty_spawn_id]}`, reading a password with `stty -echo`,
  `timestamp` formats, and `trap`: these are about the terminal, the
  user and signals, not the connection.
