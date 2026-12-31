import io
import os
import subprocess
import time

from PIL import Image
from Xlib import X, display
from Xlib.protocol import event

from world import wait_for

TABS = {"monitor": (130, 25), "summary": (212, 25), "settings": (288, 25), "about": (353, 25)}
PAUSE, CALIBRATE, CAMERA = (390, 390), (490, 390), (600, 390)
SETTINGS = {"minimalist": (653, 80), "jejeg": (480, 80), "dark": (690, 143), "titlebar off": (653, 206)}
CLOSE_BUTTON = (751, 25)
CAMERA_AREA = (34, 132, 304, 332)


class Desktop:
    def __init__(self, world, size="1000x700x24"):
        self.world = world
        numbers, inside = os.pipe()
        world.start("Xvfb", "-displayfd", inside, "-screen", 0, size, "-nolisten", "tcp", pass_fds=[inside])
        os.close(inside)
        with os.fdopen(numbers) as lines:
            self.name = f":{lines.readline().strip()}"
        world.env["DISPLAY"] = self.name

    def open(self):
        process = self.world.start(self.world.programs / "jejeg-app")
        assert self.window(), "no window appeared"
        time.sleep(1.2)
        return process

    def tool(self, *command):
        outside = {k: v for k, v in self.world.env.items() if k != "LD_PRELOAD"}
        return subprocess.run([str(c) for c in command], env=outside, capture_output=True, timeout=20).stdout

    def windows(self):
        return self.tool("xdotool", "search", "--onlyvisible", "--name", "^Jejeg$").decode().split()

    def window(self):
        found = wait_for(self.windows)
        return found[0] if found else None

    def gone(self):
        return wait_for(lambda: not self.windows())

    def click(self, place, seconds=0.8):
        self.tool("xdotool", "mousemove", "--window", self.window(), *place)
        time.sleep(0.15)
        self.tool("xdotool", "click", 1)
        time.sleep(seconds)

    def scroll(self, steps=12):
        self.tool("xdotool", "mousemove", "--window", self.window(), 400, 300)
        for _ in range(steps):
            self.tool("xdotool", "click", 5)
        time.sleep(0.5)

    def park_pointer(self):
        self.tool("xdotool", "mousemove", 995, 695)
        time.sleep(0.3)

    def picture(self):
        return Image.open(io.BytesIO(self.tool("import", "-window", self.window(), "png:-"))).convert("RGB")

    def size(self):
        return self.picture().size

    def has_frame(self):
        hints = self.tool("xprop", "-id", self.window(), "_MOTIF_WM_HINTS").decode().split("= ")[-1].split(", ")
        return len(hints) < 3 or hints[2] != "0x0"

    def ask_to_close(self):
        screen = display.Display(self.name)
        window = screen.create_resource_object("window", int(self.window()))
        data = (32, [screen.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0])
        window.send_event(event.ClientMessage(window=window, client_type=screen.intern_atom("WM_PROTOCOLS"), data=data))
        screen.sync()
        screen.close()
