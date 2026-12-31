import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import termios
import time

import pyte

LEFT, RIGHT, UP, DOWN = "\x1b[D", "\x1b[C", "\x1b[A", "\x1b[B"
BACKGROUND_QUESTION = b"\x1b]11;?"
SYNCHRONISED = re.compile(rb"\x1b\[\?2026[hl]")


class Terminal:
    def __init__(self, world, *arguments, width=90, height=26, light=False):
        self.world = world
        self.raw = b""
        self.colour = b"ffff/ffff/ffff" if light else b"1e1e/1e1e/1e1e"
        self.screen = pyte.Screen(width, height)
        self.stream = pyte.ByteStream(self.screen)
        self.fd, inside = pty.openpty()
        self.resize(width, height)
        self.process = world.start(world.jejeg, *arguments, stdin=inside, stdout=inside, stderr=inside, start_new_session=True)
        os.close(inside)

    def resize(self, width, height):
        self.screen.resize(height, width)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("4H", height, width, 0, 0))
        if hasattr(self, "process"):
            self.process.send_signal(signal.SIGWINCH)

    def read(self, seconds=0.4):
        end = time.monotonic() + seconds
        while (left := end - time.monotonic()) > 0:
            if not select.select([self.fd], [], [], left)[0]:
                return
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                return
            self.raw += data
            if BACKGROUND_QUESTION in data:
                os.write(self.fd, b"\x1b]11;rgb:" + self.colour + b"\x1b\\\x1b[?62c")
            self.stream.feed(SYNCHRONISED.sub(b"", data))

    def text(self):
        return "\n".join(line.rstrip() for line in self.screen.display)

    def cells(self):
        rows = range(self.screen.lines)
        return [[tuple(self.screen.buffer[y][x]) for x in range(self.screen.columns)] for y in rows]

    def shows(self, *words, seconds=8.0):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.read(0.1)
            if all(word in self.text() for word in words):
                return True
        return False

    def press(self, keys, seconds=0.4):
        os.write(self.fd, keys.encode())
        self.read(seconds)

    def click(self, text, row_with=""):
        for y, line in enumerate(self.text().split("\n"), 1):
            if text in line and row_with in line:
                x = line.index(text) + 2
                return self.press(f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m", 0.6)
        raise AssertionError(f"{text!r} is not on the screen:\n{self.text()}")

    def exit_code(self, seconds=5.0):
        end = time.monotonic() + seconds
        while self.process.poll() is None and time.monotonic() < end:
            self.read(0.1)
        self.read(0.1)
        try:
            return self.process.wait(0)
        except subprocess.TimeoutExpired:
            return None

    def hang_up(self):
        os.close(self.fd)
