# Shell functions for running the expectb versions of the examples in the
# expect(1) man page, the way an expect(1) script is run: you run each at
# your terminal, and the program it talks to runs on a pseudo-terminal,
# as expect(1)'s spawn would run it. expectb doesn't start programs
# itself, so run-on-pty starts the program and gives expectb the
# terminal, with the fd I/O type. Each script in test/expect-man sources
# this file and calls one of the functions below with the name of its
# example in examples/expect-man.
#
# Exits with 77 when an example can't be run here, which run-tests
# reports as skipped.

set -eu

# The top of the source tree, the tools in test/bin and the examples
TOP="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="$TOP/test/bin"
EXAMPLES="$TOP/examples/expect-man"
EXPECTB="$TOP/target/debug/expectb"
RUN_ON_PTY="$TOP/target/debug/examples/run-on-pty"

# Build expectb and run-on-pty first, so the program isn't waiting
# through a compile
(cd "$TOP" && cargo build -q -p expectb --bins --example run-on-pty) ||
    exit

# Skip the example, with exit status 77, if there is no terminal to ask
# for a password on, as for rlogin and secure-telnet, which ask with
# expect_tty_secret as their expect(1) versions do.
#
# Arguments:
#   $1  the example's name
needs_terminal() {
    if ! (: </dev/tty) 2>/dev/null; then
        echo "$1: skipped: it asks for a password, and there is no terminal"
        exit 77
    fi
}

# Run an example against responder.py, which plays the program it talks
# to and writes what it receives to a log, shown afterwards.
#
# Arguments:
#   $1    the example's name
#   $2... expectb's options, such as --interact
run_with_responder() {
    name=$1
    shift
    logdir="$(mktemp -d)"
    trap 'rm -rf "$logdir"' EXIT
    trap 'exit 1' HUP INT TERM
    log="$logdir/$name.log"
    : >"$log"
    status=0
    "$RUN_ON_PTY" python3 "$BIN/responder.py" "$name" "$log" -- \
        "$EXPECTB" "$@" "$EXAMPLES/$name.expectb" fd 3 || status=$?
    cat "$log"
    return $status
}

# Run an example against fake-login, which asks for a password,
# "secret", then runs sh, as rlogin's other end would.
#
# Arguments:
#   $1    the example's name
#   $2... expectb's options, such as --var and --interact
run_with_login() {
    name=$1
    shift
    "$RUN_ON_PTY" "$BIN/fake-login" -- \
        "$EXPECTB" "$@" "$EXAMPLES/$name.expectb" fd 3
}
