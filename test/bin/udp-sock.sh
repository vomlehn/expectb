# Shell functions for the tests of the UDP socket examples (test/*-sock),
# which run an example against a responder, udp-responder.py. Each script
# sources this file, then calls run_against with what the responder
# answers and the example.
#
# Each wait is a single one: for the responder's line saying it is bound,
# and for it to exit once it has taken every datagram sent to it, which
# the END datagram, sent after the example's, tells it. There are no
# sleeps and no polling loops.

set -eu

# Run from the top of the source tree, wherever this is run from
cd "$(dirname "$0")/../.."

HOST=127.0.0.1
PORT=9999

# Build first so the responder isn't waiting through a compile
cargo build -q -p expectb || exit

tmp=$(mktemp -d)
responder_wrap=
responder_pid=

# Kill the responder, if it is running, and remove the FIFO's directory.
# The subshell around the responder is killed first, so that it doesn't
# say the responder was killed.
cleanup() {
    if [ -n "$responder_wrap" ]; then
        kill "$responder_wrap" 2>/dev/null || true
    fi
    if [ -n "$responder_pid" ]; then
        kill "$responder_pid" 2>/dev/null || true
    fi
    rm -rf "$tmp"
}

trap cleanup EXIT
trap 'exit 1' HUP INT TERM

# Run an example against the responder.
#
# Arguments:
#   $1  Python source defining answer(data), which gives the reply's
#       bytes, or None for no reply
#   $2  the example's script
#
# Returns expectb's exit status, or 1 if the responder failed.
run_against() {
    mkfifo "$tmp/ready"
    # If the responder fails, it says so in place of its process id; not
    # if it is killed, as no one reads the FIFO then
    {
        python3 -u test/bin/udp-responder.py "$HOST" "$PORT" \
            "$tmp/ready" "$1" || {
            s=$?
            [ $s -gt 128 ] || echo failed >"$tmp/ready"
            exit $s
        }
    } &
    responder_wrap=$!
    read -r responder_pid <"$tmp/ready"
    # Gone, so that a failure after this writes a file, not a FIFO no one
    # reads
    rm "$tmp/ready"
    if [ "$responder_pid" = failed ]; then
        responder_pid=
        echo "the responder didn't start" >&2
        return 1
    fi
    status=0
    cargo run -q -p expectb -- "$2" socket:inet,dgram,udp "$HOST:$PORT" ||
        status=$?
    python3 test/bin/udp-responder.py --end "$HOST" "$PORT"
    wait "$responder_wrap" || {
        echo "the responder failed" >&2
        [ $status != 0 ] || status=1
    }
    responder_wrap=
    responder_pid=
    return $status
}
