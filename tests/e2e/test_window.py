import os
import re
import signal
import time

import numpy as np
import pytest
from PIL import ImageChops

import history
import window
from tray import Tray
from window import Desktop
from world import wait_for


@pytest.fixture
def desktop(world):
    history.write(world)
    return Desktop(world)


def lively(picture):
    return np.asarray(picture.crop(window.CAMERA_AREA).convert("L")).std() > 15


def background_colour(desktop):
    return desktop.picture().getpixel((5, 460))


def test_opens_and_keeps_its_size(world, desktop):
    process = desktop.open()
    sizes = {desktop.size()}
    for place in (window.PAUSE, window.PAUSE, window.CAMERA, window.CAMERA, *window.TABS.values()):
        desktop.click(place)
        sizes.add(desktop.size())
    assert sizes == {(780, 470)} and process.poll() is None


def test_nothing_moves_when_paused(world, desktop):
    desktop.open()
    desktop.park_pointer()
    before = desktop.picture()
    desktop.click(window.PAUSE)
    desktop.park_pointer()
    assert not world.webcam_on()
    after = desktop.picture()
    changed = np.asarray(ImageChops.difference(before, after)).any(axis=2)
    names, meters, rule = changed[293:306, 345:750], changed[205:245, 345:415], changed[272:276, 345:750]
    assert not names.any() and not meters.any() and not rule.any()
    assert changed.any()


def test_pause_calibrate_and_camera_buttons(world, desktop):
    desktop.open()
    assert world.webcam_on()
    desktop.click(window.CAMERA, 1.5)
    shown = desktop.picture()
    desktop.click(window.PAUSE, 1.5)
    assert not world.webcam_on() and not lively(desktop.picture())
    desktop.click(window.PAUSE, 2)
    assert world.webcam_on() and lively(shown) and lively(desktop.picture())
    log = len(world.webcam_log())
    desktop.click(window.CALIBRATE, 1)
    assert wait_for(lambda: len(world.webcam_log()) == log + 4, 15)


def test_picture_stream_and_other_pages(world, desktop):
    desktop.open()
    desktop.click(window.CAMERA, 1)
    with world.connect() as link:
        link.sendall(b"picture on\n")
        end, data = time.monotonic() + 3, b""
        while time.monotonic() < end:
            data += link.recv(1 << 20)
    frames = len(re.findall(rb"P [-\d.]+ [-\d.]+ [-\d.]+\n", data))
    assert 25 <= frames <= 50
    desktop.click(window.TABS["summary"])
    desktop.click(window.TABS["monitor"], 1.5)
    assert lively(desktop.picture())


def test_frozen_window_comes_back(world, desktop):
    process = desktop.open()
    desktop.click(window.CAMERA, 1)
    process.send_signal(signal.SIGSTOP)
    time.sleep(3)
    process.send_signal(signal.SIGCONT)
    time.sleep(2.5)
    assert process.poll() is None and lively(desktop.picture())


def test_settings_by_mouse(world, desktop):
    desktop.open()
    before = background_colour(desktop)
    desktop.click(window.TABS["settings"])
    desktop.click(window.SETTINGS["minimalist"])
    assert "theme = minimalist" in world.config() and background_colour(desktop) != before
    desktop.click(window.SETTINGS["jejeg"])
    assert "theme = jejeg" in world.config() and background_colour(desktop) == before


def test_light_and_dark(make_world):
    colours = {}
    for scheme in (1, 2):
        for choice in ("system", "light", "dark"):
            desktop = Desktop(make_world(f"colours = {choice}", scheme=scheme))
            desktop.open()
            colours[scheme, choice] = background_colour(desktop)
    dark, light = colours[1, "system"], colours[2, "system"]
    assert dark != light
    assert colours[1, "light"] == colours[2, "light"] == light and colours[1, "dark"] == colours[2, "dark"] == dark


def test_title_bar_can_be_the_one_of_the_desktop(world, desktop):
    desktop.open()
    assert not desktop.has_frame()
    desktop.click(window.TABS["settings"])
    desktop.click(window.SETTINGS["titlebar off"])
    assert "titlebar = off" in world.config() and desktop.has_frame()
    world.set("titlebar", "on")
    assert wait_for(lambda: not desktop.has_frame())


def test_window_buttons_follow_the_side_of_the_desktop(world, desktop):
    world.buttons("close,minimize,maximize:")
    process = desktop.open()
    desktop.click((29, 25))
    assert process.poll() == 0


def test_closing_tells_once_that_it_goes_on(world, desktop):
    process = desktop.open()
    background = world.background()
    desktop.click(window.CLOSE_BUTTON)
    assert process.poll() == 0 and world.background() == background
    assert wait_for(lambda: world.titles() == ["Jejeg is still running"])
    desktop.open()
    desktop.ask_to_close()
    assert desktop.gone() and world.titles() == ["Jejeg is still running"]


def test_only_the_newest_window_stays(world, desktop):
    first = desktop.open()
    second = desktop.open()
    assert first.poll() == 0 and second.poll() is None


def test_opens_from_the_command_and_the_tray(world, desktop):
    world.run("run")
    world.run("window")
    assert desktop.window()
    desktop.ask_to_close()
    assert desktop.gone()
    tray = Tray(world)
    tray.choose("Open window")
    assert desktop.window()
    desktop.ask_to_close()
    assert desktop.gone()
    tray.activate()
    assert desktop.window()


def test_without_tray_closing_stops_everything(make_world):
    world = make_world("tray = off")
    desktop = Desktop(world)
    desktop.open()
    desktop.ask_to_close()
    assert desktop.gone() and wait_for(lambda: not world.background())


def test_stopping_closes_the_window(world, desktop):
    desktop.open()
    world.run("stop")
    assert desktop.gone()


def test_crashed_background_closes_the_window(world, desktop):
    desktop.open()
    os.kill(world.background(), signal.SIGKILL)
    assert desktop.gone()
