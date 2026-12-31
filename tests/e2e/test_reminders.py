import time

import pytest

from tray import Tray
from world import wait_for


def start(world):
    world.run("run")
    assert wait_for(world.webcam_on)


def test_slouching_reminds_once_with_a_sound(world):
    start(world)
    world.scene("slouch")
    assert wait_for(lambda: "Sit up straight" in world.titles(), 15)
    note = next(n for n in world.notifications() if n.get("title") == "Sit up straight")
    assert note == {"title": "Sit up straight", "body": "You've been slouching for a while.", "urgency": None}
    assert wait_for(world.sounds) == ["jejeg-bell.wav"]
    assert (world.runtime / "jejeg-bell.wav").read_bytes()[:4] == b"RIFF"
    time.sleep(6)
    assert world.titles().count("Sit up straight") == 1
    world.scene("upright")
    assert wait_for(lambda: any("closed" in n for n in world.notifications()))


def test_tilting_reminds(world):
    start(world)
    world.scene("left")
    assert wait_for(lambda: "Straighten your head" in world.titles(), 15)


def test_short_slouch_does_not_remind(world):
    start(world)
    world.scene("slouch")
    time.sleep(2.5)
    world.scene("upright")
    time.sleep(6)
    assert world.titles() == [] and world.sounds() == []


def test_silent_and_indonesian(make_world):
    world = make_world("slouch_after = 3\nsound = off", language="id")
    start(world)
    world.scene("slouch")
    assert wait_for(lambda: "Duduk tegak, yuk" in world.titles(), 15)
    time.sleep(0.5)
    assert world.sounds() == []


def test_do_not_disturb_makes_reminders_urgent(make_world):
    world = make_world("slouch_after = 3\ndnd = on")
    start(world)
    world.scene("slouch")
    assert wait_for(lambda: "Sit up straight" in world.titles(), 15)
    assert next(n for n in world.notifications() if "title" in n)["urgency"] == 2


def test_no_reminders_while_paused(world):
    start(world)
    world.send("pause")
    assert wait_for(lambda: not world.webcam_on())
    world.scene("slouch")
    time.sleep(8)
    assert world.titles() == []


def test_uncalibrated_asks_once(make_world):
    world = make_world(calibrated=False)
    world.run("run")
    assert wait_for(lambda: "Jejeg needs a calibration" in world.titles(), 15)
    assert not world.webcam_on()


@pytest.mark.slow
def test_few_blinks_remind_and_urgent_notes_close_by_themselves(make_world):
    world = make_world("blink = on\nblink_min = 60\ndnd = on")
    start(world)
    assert wait_for(lambda: "Blink more" in world.titles(), 100)
    shown = time.monotonic()
    assert wait_for(lambda: any("closed" in n for n in world.notifications()), 35)
    assert 22 < time.monotonic() - shown < 30


def test_locked_screen_turns_the_webcam_off(world):
    start(world)
    tray = Tray(world)
    world.lock(True)
    assert wait_for(lambda: not world.webcam_on())
    assert wait_for(lambda: tray.title() == "Jejeg: Screen locked")
    world.lock(False)
    assert wait_for(world.webcam_on)
