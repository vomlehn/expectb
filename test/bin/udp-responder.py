"""A UDP responder for the tests of the socket examples (test/*-sock).

Usage:
    udp-responder.py HOST PORT READY ANSWER
    udp-responder.py --end HOST PORT

The first form binds HOST:PORT, writes its process id and a newline to
READY, a FIFO the test waits on, and then answers each datagram as
ANSWER, Python source that defines answer(data), says: it returns the
reply's bytes, or None for no reply. It exits once it is sent END, so the
test can wait for it to finish its output, where it slept. The second
form sends END.
"""

import os
import socket
import sys

# What ends the responder: no test's script sends it
END = b"\x00udp-responder: end\x00"


def serve(host, port, ready, source):
    """Answer datagrams until END comes.

    Args:
        host:   The address to bind.
        port:   The port to bind, as text.
        ready:  The FIFO to say the socket is bound on.
        source: Python source defining answer(data).
    """
    names = {}
    exec(source, names)  # The test's own code, from its own script
    answer = names["answer"]
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind((host, int(port)))
    with open(ready, "w", encoding="ascii") as fifo:
        fifo.write("%d\n" % os.getpid())
    while True:
        data, addr = sock.recvfrom(4096)
        if data == END:
            return
        reply = answer(data)
        if reply is not None:
            sock.sendto(reply, addr)


def end(host, port):
    """Send END, which the responder takes after every datagram before it.

    Args:
        host: The responder's address.
        port: Its port, as text.
    """
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.sendto(END, (host, int(port)))


def main():
    """Serve, or send END, as the arguments say.

    Returns:
        0, or 2 for arguments of neither form.
    """
    args = sys.argv[1:]
    if len(args) == 3 and args[0] == "--end":
        end(args[1], args[2])
    elif len(args) == 4:
        serve(*args)
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
