import operator
import os
import pathlib
import re
import subprocess
import time

import numpy as np
import pytest
from PIL import ImageChops

import history
import scenes
import window
from terminal import Terminal
from tray import Tray
from window import Desktop
from world import cpu_seconds, memory_mb, wait_for

REFERENCE = pathlib.Path(os.environ["JEJEG_REFERENCE"])
RECORDINGS = pathlib.Path(os.environ.get("JEJEG_RECORDINGS", "/nonexistent"))
SCENES = ("upright", "slouch", "close", "left", "right", "away")
LOOKS = [(theme, language) for theme in ("jejeg", "minimalist") for language in ("en", "id")]
MOVING = [(34, 112, 314, 392), (100, 195, 680, 265)]
MOVING_PIXELS = 80
MEASURED_SECONDS = 24
NOW_WIDTH, TIMELINE_HEIGHT = 3, 40
PICTURES = pathlib.Path(__file__).parents[2] / "target/different"
QUIET = "twenty = off\nslouch_after = 3600\nsound = off"


@pytest.fixture
def pair(make_world):
    def make(config=QUIET, **options):
        now = time.time()
        worlds = [make_world(config, programs=REFERENCE, **options), make_world(config, **options)]
        for world in worlds:
            history.write(world, now)
        return worlds

    return make


def agree(old, new, seconds=12, equal=operator.eq):
    result = {}

    def same():
        result["old"], result["new"] = old(), new()
        return equal(result["old"], result["new"])

    time.sleep(0.2)
    wait_for(same, seconds, 0.2)
    return result["old"], result["new"]


def outcome(world, *arguments):
    done = world.run(*arguments)
    texts = [text.replace(str(world.root), "ROOT") for text in (done.stdout, done.stderr)]
    return done.returncode, *texts


@pytest.mark.parametrize(
    "arguments",
    [
        ["help"],
        ["config"],
        ["cameras"],
        ["cameras", "1"],
        ["cameras", "9"],
        ["stats"],
        ["stop"],
        ["window", "--nonsense"],
        ["--nonsense"],
        ["--fps"],
        ["replay"],
        ["autostart"],
        ["autostart", "on"],
        ["uninstall"],
        ["install"],
    ],
    ids=" ".join,
)
def test_commands(pair, arguments):
    old, new = pair()
    assert outcome(old, *arguments) == outcome(new, *arguments)
    assert files(old) == files(new)


def files(world):
    skipped = {"jejeg", "jejeg-app"}
    found = (path for path in world.home.rglob("*") if path.is_file() and path.name not in skipped)
    return {str(path.relative_to(world.home)): path.read_bytes().replace(str(world.root).encode(), b"ROOT") for path in found}


def test_detection_on_pictures(pair):
    old, new = pair()
    pictures = [f"{old.webcam}/frames/{name}" for name in SCENES]
    assert old.run("detect", *pictures).stdout == new.run("detect", *pictures).stdout


def film(folder):
    video = folder / "film.mkv"
    person = scenes.face()
    steps = [i / 30 for i in range(30)]
    moves = [{} for _ in range(60)]
    moves += [{"down": round(110 * s)} for s in steps] + [{"down": 110}] * 45
    moves += [{"angle": 25 * s} for s in steps] + [{"angle": 25, "across": round(60 * s)} for s in steps]
    moves += [{"scale": 1 + 0.6 * s} for s in steps] + [None] * 45 + [{}] * 60
    data = b"".join(scenes.frame(person, **move) if move is not None else scenes.frame() for move in moves)
    source = ["-f", "rawvideo", "-pix_fmt", "yuyv422", "-s", "640x480", "-r", "15", "-i", "-"]
    subprocess.run(["ffmpeg", "-loglevel", "error", *source, "-c:v", "ffv1", video], input=data, check=True)
    times = "\n".join(str(round(i * 1000 / 15)) for i in range(len(moves)))
    video.with_suffix(".times").write_text(f"640 480 2 156.310 69.383 0.5048 0.385\n{times}\n")
    return video


def replayed(world, video, options):
    folder = world.root / "videos"
    folder.mkdir(exist_ok=True)
    for suffix in (".mkv", ".times"):
        link = folder / f"video{suffix}"
        if not link.is_symlink():
            link.symlink_to(video.with_suffix(suffix))
    base = folder / "video.base"
    base.unlink(missing_ok=True)
    done = world.run("replay", folder / "video.mkv", *options, timeout=300)
    assert done.returncode == 0, done.stderr
    shown = [line for line in done.stdout.splitlines() if not line.startswith(("CPU", "Saved"))]
    return shown, base.read_text() if base.exists() else None


VIDEOS = ["film", *sorted(str(path) for path in RECORDINGS.glob("*.mkv"))]


@pytest.mark.parametrize("options", [[], ["--auto"], ["--half"], ["--blink"]], ids=["steady", "auto", "half", "blinks"])
@pytest.mark.parametrize("video", VIDEOS, ids=[f"video{i}" for i in range(len(VIDEOS))])
def test_detection_on_video(pair, tmp_path, video, options):
    video = film(tmp_path) if video == "film" else pathlib.Path(video)
    old, new = pair()
    same = replayed(old, video, options) == replayed(new, video, options)
    assert same, "the answers differ"


def without_time(screen):
    screen.read(0.05)
    rows = screen.cells()
    for row in rows:
        text = "".join(cell[0] for cell in row)
        for found in re.finditer(r"\d+:\d\d", text) if "for " in text or "selama " in text else ():
            for x in range(*found.span()):
                row[x] = None
    return rows


@pytest.mark.parametrize("theme, language", LOOKS)
@pytest.mark.parametrize("width, height", [(90, 26), (40, 45), (30, 8), (140, 50)])
def test_terminal(pair, theme, language, width, height):
    worlds = pair(f"{QUIET}\ntheme = {theme}", language=language)
    screens = [Terminal(world, width=width, height=height) for world in worlds]

    def compare(name):
        old, new = agree(*(lambda screen=screen: without_time(screen) for screen in screens))
        assert old == new, f"{name}\n{screens[0].text()}\n---\n{screens[1].text()}"

    for scene in SCENES:
        for world in worlds:
            world.scene(scene)
        time.sleep(2)
        compare(scene)
    for keys in ("2", "3", "\x1b[B" * 4, "\x1b[B" * 20, "1", "p", "p"):
        for screen in screens:
            screen.press(keys)
        compare(repr(keys))


def alike(old, new):
    if old.size != new.size:
        return False
    different = np.asarray(ImageChops.difference(old, new)).any(axis=2)
    moving = 0
    for left, top, right, bottom in MOVING:
        moving += different[top:bottom, left:right].sum()
        different[top:bottom, left:right] = False
    return not different.any() and moving <= MOVING_PIXELS


def alike_except_now(old, new):
    if old.size != new.size:
        return False
    different = np.asarray(ImageChops.difference(old, new)).any(axis=2)
    columns = np.flatnonzero(different.any(axis=0))
    rows = np.flatnonzero(different.any(axis=1))
    return not len(columns) or (np.ptp(columns) <= NOW_WIDTH and np.ptp(rows) <= TIMELINE_HEIGHT)


@pytest.mark.parametrize("scheme", [1, 2], ids=["dark", "light"])
@pytest.mark.parametrize("theme, language", LOOKS)
def test_window(pair, theme, language, scheme):
    worlds = pair(f"{QUIET}\ntheme = {theme}", language=language, scheme=scheme)
    desktops = [Desktop(world) for world in worlds]
    for desktop in desktops:
        desktop.open()

    def compare(name):
        for desktop in desktops:
            desktop.park_pointer()
        same = alike_except_now if name == "summary" else alike
        old, new = agree(*(desktop.picture for desktop in desktops), equal=same)
        if not same(old, new):
            PICTURES.mkdir(parents=True, exist_ok=True)
            files = [PICTURES / f"{theme}-{language}-{scheme}-{name}-{version}.png" for version in ("old", "new")]
            old.save(files[0])
            new.save(files[1])
            pytest.fail(f"{name} looks different, see {files[0]} and {files[1]}")

    for scene in SCENES:
        for world in worlds:
            world.scene(scene)
        time.sleep(1.5)
        compare(scene)
    for world in worlds:
        world.scene("upright")
    tabs = tab_places(desktops[0].picture())
    for name, place in (("pause", window.PAUSE if theme == "jejeg" else (75, 370)), *tabs):
        for desktop in desktops:
            desktop.click(place)
        compare(name)
        if name == "settings":
            for desktop in desktops:
                desktop.scroll()
            compare("settings-end")


def tab_places(picture):
    bar = np.asarray(picture.convert("L")).astype(int)[16:34, 100:640]
    ink = (abs(bar - bar[0, 0]) > 60).any(axis=0)
    starts = [x for x in range(12, len(ink)) if ink[x] and not ink[x - 12 : x].any()]
    return list(zip(("monitor", "summary", "settings", "about"), ((100 + x + 10, 25) for x in starts[-4:])))


@pytest.mark.parametrize("theme, language", LOOKS)
def test_tray(pair, theme, language):
    worlds = pair(f"{QUIET}\ntheme = {theme}", language=language)
    for world in worlds:
        world.run("run")
    trays = [Tray(world) for world in worlds]
    look = [lambda tray=tray: (tray.title(), tray.labels(), tray.icon()) for tray in trays]
    for scene in SCENES:
        for world in worlds:
            world.scene(scene)
        time.sleep(2)
        old, new = agree(*look)
        assert old[:2] == new[:2] and old[2] == new[2]
    for world in worlds:
        world.send("pause")
    time.sleep(1)
    old, new = agree(*look)
    assert old[:2] == new[:2] and old[2] == new[2]


@pytest.mark.parametrize("sound", ["knock", "bell", "marimba", "glass"])
@pytest.mark.parametrize("language", ["en", "id"])
def test_reminders_and_sounds(pair, sound, language):
    worlds = pair(f"slouch_after = 3\nsound = {sound}", language=language)
    for world in worlds:
        world.run("run")
        world.scene("slouch")
    assert all(wait_for(world.notifications, 15) and wait_for(world.sounds) for world in worlds)
    old, new = worlds
    assert old.notifications() == new.notifications() and old.sounds() == new.sounds()
    name = f"jejeg-{sound}.wav"
    assert (old.runtime / name).read_bytes() == (new.runtime / name).read_bytes()


@pytest.mark.performance
@pytest.mark.parametrize("state", ["background", "blinks", "window", "paused"])
def test_performance(pair, state):
    worlds = pair(f"{QUIET}\nblink = {'on' if state == 'blinks' else 'off'}")
    processes = []
    for world in worlds:
        world.run("run")
        desktop = Desktop(world) if state == "window" else None
        opened = [desktop.open().pid] if desktop else []
        if state == "paused":
            world.send("pause")
        processes.append([world.background(), *opened])
    time.sleep(6)
    before = [sum(map(cpu_seconds, group)) for group in processes]
    time.sleep(MEASURED_SECONDS)
    cpu = [(sum(map(cpu_seconds, group)) - start) / MEASURED_SECONDS * 100 for group, start in zip(processes, before)]
    memory = [sum(map(memory_mb, group)) for group in processes]
    print(f"\n{state}: memory {memory[0]:.1f} -> {memory[1]:.1f} MB, CPU {cpu[0]:.2f} -> {cpu[1]:.2f} %")
    assert memory[1] <= memory[0] * 1.05 + 0.5
    assert cpu[1] <= cpu[0] * 1.25 + 0.05


@pytest.mark.performance
def test_program_size():
    current = pathlib.Path(os.environ["JEJEG_PROGRAMS"])
    for name in ("jejeg", "jejeg-app"):
        assert (current / name).stat().st_size <= (REFERENCE / name).stat().st_size * 1.03
