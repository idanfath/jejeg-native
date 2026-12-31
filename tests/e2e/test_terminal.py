import os
import signal
import time

import pytest

from terminal import DOWN, RIGHT, Terminal
from world import wait_for


def test_first_start_calibrates_and_watches(make_world):
    world = make_world("slouch_after = 5\nblink = off", calibrated=False)
    screen = Terminal(world)
    assert screen.shows("NOT CALIBRATED YET", "Sit up straight and press c")
    background = world.background()
    assert os.getsid(background) == background
    assert not world.webcam_on()
    screen.press("c")
    assert screen.shows("CALIBRATING", "Sit straight, look at the screen")
    assert screen.shows("Hold still")
    assert screen.shows("UPRIGHT", seconds=12)
    saved = (world.settings.parent / "calibration-test-webcam").read_text().split()
    assert saved[0] == "2" and 150 < float(saved[1]) < 165
    assert "Jejeg needs a calibration" not in world.titles()


@pytest.mark.parametrize(
    "scene, state, reason",
    [
        ("slouch", "SLOUCHING", "Head lower for 0:0"),
        ("close", "SLOUCHING", "Closer to the screen for 0:0"),
        ("left", "TILTED", "Head tilted"),
        ("right", "TILTED", "Head tilted"),
        ("away", "AWAY", "No face visible"),
    ],
)
def test_states(world, scene, state, reason):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT", "Head at your calibrated position")
    world.scene(scene)
    assert screen.shows(state, reason, seconds=12)
    world.scene("upright")
    assert screen.shows("UPRIGHT")


def test_left_and_right_are_told_apart(world):
    screen = Terminal(world)
    screen.shows("UPRIGHT")
    seen = []
    for scene in ("left", "right"):
        world.scene(scene)
        assert screen.shows(f"Head tilted {'right' if scene == 'left' else 'left'}")
        seen.append(screen.text())
    assert seen[0] != seen[1]


def test_level_is_drawn_and_hidden_in_the_minimalist_theme(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    assert "▀▀▀" in screen.text()
    screen.press("3")
    assert "› Theme" in screen.text()
    screen.press(RIGHT)
    assert "theme = minimalist" in world.config() and "[Minimalist]" in screen.text()
    screen.press("1")
    assert screen.shows("Upright") and "▀" not in screen.text()


def test_pause_and_resume(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT") and world.webcam_on()
    screen.press("p")
    assert screen.shows("PAUSED", "Webcam is off", "p resume") and wait_for(lambda: not world.webcam_on())
    screen.press("p")
    assert screen.shows("UPRIGHT", "p pause") and world.webcam_on()


def test_keys_and_tabs_stay_in_place(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    places = set()
    for page in "123":
        screen.press(page)
        lines = screen.text().split("\n")
        tabs = next(i for i, line in enumerate(lines) if "1 Monitor" in line)
        keys = next(i for i, line in enumerate(lines) if "q close" in line)
        places.add((tabs, lines[tabs].index("1 Monitor"), keys, lines[keys].index("q close")))
    assert len(places) == 1


@pytest.mark.parametrize("width, height", [(40, 45), (30, 8), (120, 40), (90, 26)])
def test_sizes(world, width, height):
    screen = Terminal(world, width=width, height=height)
    assert screen.shows("Jejeg", "q close" if width >= 40 else "q")
    screen.resize(90, 26)
    assert screen.shows("1 Monitor", "2 Summary", "3 Settings")


def test_blink_setting_applies_at_once(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT", "off")
    opened = len(world.webcam_log())
    screen.press("3")
    screen.click("On", row_with="Blinks") if "Blinks" in screen.text() else screen.press(DOWN * 5 + RIGHT, 1)
    assert wait_for(lambda: "blink = off" not in world.config())
    assert wait_for(lambda: len(world.webcam_log()) == opened + 2)
    screen.press("1")
    assert screen.shows("measuring")


def test_two_screens(world):
    first, second = Terminal(world), Terminal(world)
    assert first.shows("UPRIGHT") and second.shows("UPRIGHT")
    second.press("q")
    assert second.exit_code() == 0
    assert first.shows("UPRIGHT") and world.background()


def test_frozen_screen_comes_back(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.process.send_signal(signal.SIGSTOP)
    time.sleep(3)
    screen.process.send_signal(signal.SIGCONT)
    world.scene("slouch")
    assert screen.shows("SLOUCHING")


def test_closing_leaves_it_in_the_tray_and_restores_the_terminal(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    background = world.background()
    screen.press("q")
    assert screen.exit_code() == 0
    assert b"still running" in screen.raw
    assert b"\x1b[?1049l" in screen.raw and b"\x1b[?25h" in screen.raw
    assert world.background() == background and world.webcam_on()


def test_closed_terminal_window_leaves_it_running(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    background = world.background()
    screen.hang_up()
    assert wait_for(lambda: screen.process.poll() is not None)
    assert world.background() == background


def test_without_tray_closing_stops_everything(make_world):
    world = make_world("tray = off")
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("q")
    assert screen.exit_code() == 0
    assert b"stopped" in screen.raw
    assert not world.background() and not world.webcam_on()
    assert not (world.runtime / "jejeg.sock").exists()


def test_capital_q_stops_everything(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("Q")
    assert screen.exit_code() == 0 and not world.background()


def test_background_stopping_closes_the_screen(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    world.run("stop")
    assert screen.exit_code() is not None
