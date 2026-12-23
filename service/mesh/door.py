"""Joins one Mesh Gateway session to Commander on another computer.

Runs on the computer that has the Gateway, in two roles:

  door.py wait SOCKET    The only command the other computer's SSH key may run.
                         Waits for one session, then passes it through. Ends
                         when the session or the SSH connection ends.
  door.py enter SOCKET   What the Gateway starts to open a session.

Neither role reads or changes what passes through. Only this account can use
the socket.
"""

import os
import select
import socket
import struct
import sys
import time

QUIET = 20  # seconds without an answer before a session is given up
CHUNK = 65536


def send(target, data):
    while data:
        data = data[os.write(target, data):]


def passes(source, target):
    """Pass on what is ready. False when that side has ended."""
    data = os.read(source, CHUNK)
    send(target, data)
    return bool(data)


def join(line, impatient):
    """Copy both ways between the socket and standard input and output."""
    asked = None
    while True:
        left = None if asked is None else max(0, asked + QUIET - time.monotonic())
        ready, _, _ = select.select([0, line], [], [], left)
        if not ready:
            return 1
        if line in ready:
            if not passes(line, 1):
                return 0
            asked = None
        if 0 in ready:
            if not passes(0, line):
                return 0
            if impatient and asked is None:
                asked = time.monotonic()


def wait(path):
    os.umask(0o077)
    fresh = f"{path}.{os.getpid()}"
    with socket.socket(socket.AF_UNIX) as door:
        door.bind(fresh)
        mine = os.stat(fresh).st_ino
        try:
            door.listen(1)
            os.replace(fresh, path)  # takes over from a connection that died
            while True:
                ready, _, _ = select.select([door, 0], [], [])
                if 0 in ready:
                    return 0  # the other computer left, or spoke out of turn
                line, _ = door.accept()
                user = struct.unpack("3i", line.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))[1]
                if user == os.getuid():
                    break
                line.close()
        finally:
            for name in (fresh, path):
                try:
                    if os.stat(name).st_ino == mine:
                        os.unlink(name)
                except FileNotFoundError:
                    pass
    with line:
        return join(line.fileno(), False)


def enter(path):
    with socket.socket(socket.AF_UNIX) as line:
        try:
            line.connect(path)
        except OSError:
            return 1
        return join(line.fileno(), True)


if __name__ == "__main__":
    roles = {"wait": wait, "enter": enter}
    if len(sys.argv) != 3 or sys.argv[1] not in roles:
        sys.exit("usage: door.py wait|enter SOCKET")
    try:
        sys.exit(roles[sys.argv[1]](sys.argv[2]))
    except (BrokenPipeError, ConnectionResetError):
        sys.exit(0)
