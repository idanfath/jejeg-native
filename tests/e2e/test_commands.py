import os
import signal
import subprocess
import time

import pytest

import history
from terminal import Terminal
from world import wait_for


def test_run_and_stop(world):
    started = world.run("run")
    assert started.returncode == 0 and "Jejeg is watching" in started.stdout and world.background()
    assert "Already running" in world.run("run").stdout
    assert "stop" in world.run("--line").stderr
    assert "stopped" in world.run("stop").stdout and not world.background()
    assert "isn't running" in world.run("stop").stdout


def test_starts_after_a_crash(world):
    world.run("run")
    os.kill(world.background(), signal.SIGKILL)
    assert wait_for(lambda: not world.background()) and (world.runtime / "jejeg.sock").exists()
    assert world.run("run").returncode == 0 and world.background()


def test_cameras(world):
    world.add_webcam("Second Webcam")
    assert world.run("cameras").stdout.splitlines() == [
        "* 1  Test Webcam  (/dev/video0, calibrated)",
        "  2  Second Webcam  (/dev/video2, not calibrated)",
    ]
    assert world.run("cameras", "2").stdout == "Using Second Webcam.\n"
    assert "camera = Second Webcam" in world.config()
    assert world.run("cameras", "3").returncode == 1


def test_missing_webcam_is_explained(make_world):
    world = make_world("camera = Gone")
    assert Terminal(world).shows("NO PICTURE", "isn't connected: Gone")


def test_compressed_webcam_is_explained(make_world):
    world = make_world(env={"JEJEG_TEST_WEBCAM_MJPEG": "1"})
    assert "/dev/video0 has no uncompressed (YUYV) mode" in world.run("--line", "--seconds", "1").stderr


@pytest.mark.parametrize("scene, state", [("upright", "UPRIGHT"), ("slouch", "SLOUCH"), ("left", "TILTED"), ("away", "AWAY")])
def test_line(world, scene, state):
    world.scene(scene)
    lines = world.run("--line", "--seconds", "4").stdout.splitlines()
    assert lines[-1].startswith(state) and "RAM" in lines[-1]


def test_stats_and_autostart(world):
    history.write(world)
    assert "81%" in world.run("stats").stdout
    entry = world.home / ".config/autostart/jejeg.desktop"
    world.run("autostart", "on")
    assert entry.exists() and "start at login: on" in world.run("autostart").stdout
    world.run("autostart", "off")
    assert not entry.exists() and "start at login: off" in world.run("autostart").stdout


def test_config_reports_mistakes(make_world):
    world = make_world("sensitivity = lots\nunknown = 1")
    shown = world.run("config").stdout
    assert "ignored: sensitivity = lots" in shown and "ignored: unknown = 1" in shown


def test_help_and_unknown_options(world):
    assert "jejeg calibrate" in world.run("help").stdout
    wrong = world.run("--nonsense")
    assert wrong.returncode == 1 and "unknown option --nonsense" in wrong.stderr


def test_record_and_replay(world):
    assert world.run("record", "--seconds", "4").returncode == 0
    video = next((world.data / "recordings").glob("*.mkv"))
    assert video.stat().st_mode & 0o077 == 0
    first, second = world.run("replay", video), world.run("replay", video)
    assert "upright 100%" in first.stdout and "Saved as the base" in first.stdout
    assert "same state         100.0% of the time" in second.stdout


def wait_for_line(lines, label):
    sent = time.monotonic()
    for line in lines:
        waited = time.monotonic() - sent
        if line.split("\t")[1:2] == [label]:
            return waited
        assert waited < 10, f"no {label}"
    raise AssertionError(f"disconnected before {label}")


def test_every_click_is_answered_before_the_webcam_moves(make_world):
    world = make_world("slouch_after = 5", env={"JEJEG_TEST_WEBCAM_DELAY_MS": "1500"})
    world.run("run")
    with world.connect() as link:
        lines = link.makefile(encoding="latin1")
        wait_for_line(lines, "Upright")
        for command, label in (("pause", "Paused"), ("pause", "Starting")):
            link.sendall(f"{command}\n".encode())
            assert wait_for_line(lines, label) < 0.3
        assert wait_for_line(lines, "Upright") > 1
        link.sendall(b"calibrate\n")
        assert wait_for_line(lines, "Calibrating") < 0.3


def test_a_viewer_that_stops_reading_holds_nobody_up(world):
    world.run("run")
    with world.connect() as stuck, world.connect() as link:
        stuck.sendall(b"picture on\n")
        lines = link.makefile(encoding="latin1")
        wait_for_line(lines, "Upright")
        time.sleep(4)
        link.sendall(b"pause\n")
        assert wait_for_line(lines, "Paused") < 0.5


def test_install_update_and_uninstall(world):
    installed = world.home / ".local/bin/jejeg"
    entry = world.home / ".local/share/applications/jejeg.desktop"
    login = world.home / ".config/autostart/jejeg.desktop"
    assert "isn't installed" in world.run("uninstall").stdout
    world.run("autostart", "on")
    assert "Installed" in world.run("install").stdout
    assert os.access(installed, os.X_OK) and os.access(installed.with_name("jejeg-app"), os.X_OK)
    assert (world.home / ".local/share/icons/hicolor/scalable/apps/jejeg.svg").exists()
    assert "jejeg-app" in entry.read_text() and "Terminal=false" in entry.read_text()
    assert str(installed) in login.read_text()
    subprocess.run(["desktop-file-validate", entry], check=True)
    world.run("run", program=installed)
    assert "is running" in world.run("install").stdout
    assert world.run("install", program=installed).returncode == 0
    assert world.run("uninstall", program=installed).returncode == 0
    assert not any(path.exists() for path in (installed, installed.with_name("jejeg-app"), entry, login))
    assert not world.background() and world.settings.exists()


def test_installed_icon_is_newer_than_the_icon_cache(world):
    theme = world.home / ".local/share/icons/hicolor"
    theme.mkdir(parents=True)
    cache = theme / "icon-theme.cache"
    cache.touch()
    yesterday = time.time() - 86400
    for path in (cache, theme):
        os.utime(path, (yesterday, yesterday))
    world.run("install")
    assert theme.stat().st_mtime > cache.stat().st_mtime


def test_install_without_the_window_opens_the_terminal(world):
    (world.programs / "jejeg-app").unlink()
    world.run("install")
    assert "Terminal=true" in (world.home / ".local/share/applications/jejeg.desktop").read_text()
    assert world.run("window").returncode == 1
