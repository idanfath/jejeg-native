import asyncio
import json
import os
import pathlib
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

from dbus_fast import Message, MessageType
from dbus_fast.aio import MessageBus

import scenes

HERE = pathlib.Path(__file__).parent
CALIBRATION = "2 156.310 69.383 0.5048 0.385"
DARK, LIGHT = 1, 2


def wait_for(check, seconds=8.0, every=0.05):
    end = time.monotonic() + seconds
    while True:
        value = check()
        if value or time.monotonic() > end:
            return value
        time.sleep(every)


def executable(path, text):
    path.write_text(text)
    path.chmod(0o755)


class World:
    def __init__(self, programs, webcam, config="", language="en", calibrated=True, scheme=DARK, env=()):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="jejeg-"))
        self.home = self.root / "home"
        self.runtime = self.root / "run"
        self.webcam = self.root / "webcam"
        self.tools = self.root / "tools"
        self.programs = self.root / "programs"
        for folder in (self.home, self.runtime, self.webcam, self.tools, self.programs):
            folder.mkdir(mode=0o700)
        for name in ("jejeg", "jejeg-app"):
            shutil.copy(programs / name, self.programs)
        self.jejeg = self.programs / "jejeg"
        self.settings = self.home / ".config/jejeg/config"
        self.data = self.home / ".local/share/jejeg"
        self.settings.parent.mkdir(parents=True)
        self.data.mkdir(parents=True)
        self.settings.write_text(f"language = {language}\n{config}\n")
        self.env = self._environment(webcam) | dict(env)
        self.children = []
        self._add_webcam("video0", "Test Webcam")
        self.frames()
        self.scene("upright")
        if calibrated:
            self.calibrate_file()
        self._start_services(scheme)

    def _environment(self, webcam):
        bus = f"unix:path={self.root}/bus"
        return {
            "PATH": f"{self.tools}:/usr/bin:/bin",
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "COLORTERM": "truecolor",
            "XDG_RUNTIME_DIR": str(self.runtime),
            "XDG_SESSION_TYPE": "x11",
            "DBUS_SESSION_BUS_ADDRESS": bus,
            "DBUS_SYSTEM_BUS_ADDRESS": bus,
            "LD_PRELOAD": str(webcam),
            "JEJEG_TEST_WEBCAM": str(self.webcam),
        }

    def _start_services(self, scheme):
        self.played = self.root / "played"
        self.played.touch()
        executable(self.tools / "pw-play", f'#!/bin/sh\necho "$1" >> {self.played}\n')
        self.buttons(":minimize,maximize,close")
        outside = {k: v for k, v in self.env.items() if k != "LD_PRELOAD"}
        self.start("dbus-daemon", "--session", "--nofork", f"--address={self.env['DBUS_SESSION_BUS_ADDRESS']}", env=outside)
        assert wait_for((self.root / "bus").exists)
        self.start(sys.executable, HERE / "services.py", self.root, scheme, env=outside)
        assert wait_for((self.root / "ready").exists)

    def _add_webcam(self, device, name):
        folder = self.webcam / "devices" / device
        folder.mkdir(parents=True)
        (folder / "index").write_text("0\n")
        (folder / "name").write_text(f"{name}\n")

    def add_webcam(self, name):
        self._add_webcam("video2", name)

    def frames(self):
        shared = pathlib.Path(tempfile.gettempdir()) / f"jejeg-frames-{os.getuid()}-{os.getpid()}"
        if not shared.exists():
            scenes.write(shared)
        (self.webcam / "frames").symlink_to(shared)

    def scene(self, name):
        new = self.webcam / "scene.new"
        new.write_text(f"{name} 1000\n")
        new.rename(self.webcam / "scene")

    def calibrate_file(self, name="Test Webcam"):
        (self.settings.parent / f"calibration-{name.lower().replace(' ', '-')}").write_text(CALIBRATION)

    def buttons(self, layout):
        executable(self.tools / "gsettings", f"#!/bin/sh\necho \"'{layout}'\"\n")

    def start(self, *command, env=None, **options):
        options = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL} | options
        child = subprocess.Popen([str(c) for c in command], env=env or self.env, **options)
        self.children.append(child)
        return child

    def run(self, *arguments, program=None, timeout=30):
        command = [str(a) for a in (program or self.jejeg, *arguments)]
        return subprocess.run(command, env=self.env, capture_output=True, text=True, timeout=timeout)

    def config(self):
        return self.settings.read_text()

    def set(self, key, value):
        lines = [line for line in self.config().splitlines() if not line.startswith(f"{key} =")]
        self.settings.write_text("\n".join([*lines, f"{key} = {value}"]) + "\n")
        if self.background():
            self.send("reload")

    def webcam_log(self):
        log = self.webcam / "log"
        return log.read_text().split() if log.exists() else []

    def webcam_on(self):
        return self.webcam_log()[-1:] == ["on"]

    def sounds(self):
        return [pathlib.Path(line).name for line in self.played.read_text().split()]

    def notifications(self):
        log = self.root / "notifications"
        return [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []

    def titles(self):
        return [n["title"] for n in self.notifications() if "title" in n]

    def connect(self):
        link = socket.socket(socket.AF_UNIX)
        link.settimeout(10)
        link.connect(str(self.runtime / "jejeg.sock"))
        return link

    def send(self, *commands):
        with self.connect() as link:
            link.sendall("".join(f"{c}\n" for c in commands).encode())

    def background(self):
        for folder in pathlib.Path("/proc").iterdir():
            if not folder.name.isdigit():
                continue
            try:
                command = (folder / "cmdline").read_bytes().split(b"\0")
            except OSError:
                continue
            if command[1:3] == [b"run", b"--foreground"] and command[0].startswith(str(self.root).encode()):
                return int(folder.name)
        return None

    def call(self, name, path, interface, member, signature="", *body):
        async def ask():
            bus = await MessageBus(bus_address=self.env["DBUS_SESSION_BUS_ADDRESS"]).connect()
            try:
                return await bus.call(Message(name, path, interface, member, signature=signature, body=list(body)))
            finally:
                bus.disconnect()

        reply = asyncio.run(ask())
        assert reply.message_type is not MessageType.ERROR, reply.body
        return reply.body

    def lock(self, locked):
        self.call("org.freedesktop.login1", "/org/freedesktop/login1/session/_31", "org.freedesktop.login1.Session", "SetLockedHint", "b", locked)

    def close(self):
        for child in reversed(self.children):
            child.send_signal(signal.SIGCONT)
            child.kill()
            child.wait()
        while background := self.background():
            os.kill(background, signal.SIGKILL)
            time.sleep(0.05)
        shutil.rmtree(self.root)


def cpu_seconds(process):
    clock_of_process = (~process << 3) | 2
    return time.clock_gettime(clock_of_process)


def memory_mb(process):
    for line in pathlib.Path(f"/proc/{process}/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            return int(line.split()[1]) / 1024
    raise ProcessLookupError(process)
