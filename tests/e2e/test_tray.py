from tray import Tray
from world import wait_for


def start(world):
    world.run("run")
    assert wait_for(world.webcam_on)
    return Tray(world)


def test_icon_and_title_follow_the_state(world):
    tray = start(world)
    icons = {}
    for scene, title in (("upright", "Upright"), ("slouch", "Slouching"), ("left", "Tilted"), ("away", "Away")):
        world.scene(scene)
        assert wait_for(lambda: tray.title() == f"Jejeg: {title}", 15), title
        icons[title] = tray.icon()
    world.send("pause")
    assert wait_for(lambda: tray.title() == "Jejeg: Paused")
    icons["Paused"] = tray.icon()
    assert len(set(icons.values())) == 5 and {len(i) for i in icons.values()} == {64 * 64 * 4}


def test_menu(world):
    tray = start(world)
    assert wait_for(lambda: "Upright" in tray.labels())
    assert tray.labels() == ["Open window", "Upright", "Today: nothing yet", "Pause", "Calibrate", "Quit"]
    tray.choose("Pause")
    assert wait_for(lambda: "Resume" in tray.labels()) and not world.webcam_on()
    tray.choose("Resume")
    assert wait_for(world.webcam_on)
    tray.choose("Quit")
    assert wait_for(lambda: not world.background()) and not world.webcam_on()


def test_menu_language_changes_at_once(world):
    tray = start(world)
    world.set("language", "id")
    assert wait_for(lambda: {"Buka jendela", "Jeda", "Kalibrasi", "Keluar"} <= set(tray.labels()))


def test_calibrating_from_the_menu_tells_how_it_went(world):
    tray = start(world)
    tray.choose("Calibrate")
    assert wait_for(lambda: "Sit up straight" in world.titles())
    assert wait_for(lambda: "Calibrated" in world.titles(), 14)
    world.scene("away")
    tray.choose("Calibrate")
    assert wait_for(lambda: "Calibration failed" in world.titles(), 14)


def test_minimalist_icon(world):
    tray = start(world)
    assert wait_for(lambda: tray.title() == "Jejeg: Upright")
    normal = tray.icon()
    world.set("theme", "minimalist")
    assert wait_for(lambda: tray.icon() != normal)
