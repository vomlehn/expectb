# Shell functions for the tests of examples/http, which fetch a page from
# example.com over the Internet. Each script in test/http sources this
# file and calls fetch with an address family.
#
# Exits with 77 when a family can't be used here, which run-tests reports
# as skipped.

set -eu

# The top of the source tree, expectb and the host the page comes from
TOP="$(cd "$(dirname "$0")/../.." && pwd)"
EXPECTB="$TOP/target/debug/expectb-all"
HOST=example.com

(cd "$TOP" && cargo build -q -p expectb-all) || exit

# Fetch the page with examples/http/fetch.expectb over TCP to port 80.
#
# Arguments:
#   $1  the socket's address family: inet for IPv4, inet6 for IPv6
#   ... options for expectb
fetch() {
    family=$1
    shift
    if [ "$family" = inet6 ] && ! ip -6 route show default 2>/dev/null |
        grep -q .; then
        echo "skipped: this host has no IPv6 route to the Internet"
        exit 77
    fi
    "$EXPECTB" "$@" --var "host=$HOST" "$TOP/examples/http/fetch.expectb" \
        "socket:$family,stream,tcp" "$HOST:80"
}
