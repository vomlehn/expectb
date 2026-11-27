"""Play the other end of the expect(1) man page examples.

Run as: python3 responder.py example log

run-on-pty starts the responder on a pseudo-terminal, as an expect(1)
script spawns the program it talks to, and gives expectb the terminal's
other side. The responder plays the part of that
program on its standard input and output, writes what it receives to the
file log, since anything it printed would go to expectb, and exits when
expectb closes the terminal.

Its terminal is left as a program usually finds it for what it reads:
what expectb sends is echoed back, and a return expectb sends arrives as
a newline, as with any program expect(1) spawns. What the responder sends
goes out unchanged, so that expectb receives exactly the bytes the man
page says the program produced, such as "abcdefgh\n", not "abcdefgh\r\n".
"""

import os
import sys
import termios
import time


class Conn:
    """The responder's end of the conversation: its standard input and
    output.

    Attributes:
        log: the file what it receives is written to.
    """

    def __init__(self, log):
        """Make the connection.

        Args:
            log: the file to write what is received to.
        """
        self.log = log
        # Turn off output processing, which would send a newline as a
        # return and a newline
        if os.isatty(1):
            attrs = termios.tcgetattr(1)
            attrs[1] &= ~termios.OPOST
            termios.tcsetattr(1, termios.TCSANOW, attrs)

    def recv(self, size):
        """Receive up to a number of bytes.

        Args:
            size: the most bytes to receive.

        Returns:
            The bytes, or b"" once expectb has closed the terminal.
        """
        try:
            return os.read(0, size)
        except OSError:
            # A pseudo-terminal whose other end has closed gives EIO
            return b""

    def sendall(self, data):
        """Send bytes.

        Args:
            data: the bytes.
        """
        while data:
            data = data[os.write(1, data):]


def print(text):
    """Write a line to the log, at once.

    Args:
        text: the line.
    """
    CONN.log.write(text + "\n")
    CONN.log.flush()


def recv_until(conn, end):
    """Receive bytes until a given ending, or until the peer closes.

    Args:
        conn: the connection.
        end:  the bytes that end what is wanted.

    Returns:
        The bytes received, including the ending if it arrived.
    """
    data = b""
    while not data.endswith(end):
        chunk = conn.recv(1)
        if not chunk:
            break
        data += chunk
    return data


def recv_all(conn, start):
    """Receive until the peer closes, printing when each piece arrives.

    Args:
        conn:  the connection.
        start: the time the responder started, from time.monotonic().
    """
    while True:
        data = conn.recv(4096)
        if not data:
            return
        print("responder received %r after %.1f s"
              % (data, time.monotonic() - start))


def send_lines(conn, lines):
    """Send lines with a short pause before each, as a dialer would.

    Args:
        conn:  the connection.
        lines: the lines to send, each ending in CR LF.
    """
    for line in lines:
        time.sleep(0.1)
        conn.sendall(line)


def login(conn, start):
    """Report a busy line and a redial, then a connection."""
    send_lines(conn, [b"dialing 555-1234\r\n", b"busy\r\n",
                      b"dialing 555-1234\r\n", b"connected\r\n"])
    recv_all(conn, start)


def uart_speed(conn, start):
    """Change speed, ignoring input until the "hardware" is ready. The
    returns expectb sends arrive as newlines, as the terminal makes them."""
    print("responder received %r" % recv_until(conn, b"\n"))
    ready = time.monotonic() + 2.5
    while True:
        data = recv_until(conn, b"\n")
        if not data:
            return
        if time.monotonic() < ready:
            print("responder ignored %r: not ready" % data)
        else:
            print("responder received %r: ready" % data)
            conn.sendall(b"> ")
            break
    recv_all(conn, start)


def send_text(text):
    """Make a part that sends fixed text, then prints what it receives.

    Args:
        text: the bytes to send.

    Returns:
        A function to play that part.
    """
    def part(conn, start):
        conn.sendall(text)
        recv_all(conn, start)
    return part


PARTS = {
    "indices": send_text(b"abbbcabkkkka\n"),
    "leftover": send_text(b"abcdefgh\n"),
    "login-glob": login,
    "login-regexp": login,
    "secure-telnet": send_text(b""),
    "send-hello": send_text(b""),
    "send-human": send_text(b""),
    "uart-speed": uart_speed,
}


def main():
    """Play the part for the example named, on standard input and output."""
    global CONN
    part = PARTS[sys.argv[1]]
    with open(sys.argv[2], "w") as log:
        CONN = Conn(log)
        part(CONN, time.monotonic())


if __name__ == "__main__":
    main()
