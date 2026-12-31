import time

import history
from terminal import Terminal


def test_summary_shows_today_and_the_week(world):
    history.write(world)
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("2")
    assert screen.shows("81%", "watched")
    for percent in ("77%", "87%", "59%", "86%", "91%"):
        assert percent in screen.text()


def test_statistics_are_added_to_the_saved_ones(world):
    line = history.write(world)
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    before = time.localtime()
    time.sleep(3)
    screen.press("Q")
    assert screen.exit_code() == 0
    today = (world.data / "days").read_text().splitlines()[0].split()
    if time.localtime().tm_mday != before.tm_mday:
        return
    assert today[0] == time.strftime("%Y-%m-%d") and 4982 <= float(today[1]) < 5010 and today[2:4] == ["900", "240"]
    saved = (world.data / "today").read_text().split()[1]
    minute = before.tm_hour * 60 + before.tm_min
    assert saved[minute] in "u" + line[minute]
    assert all(saved[i] == line[i] for i in range(1440) if not minute <= i <= minute + 1)


def test_settings_by_mouse_are_saved_with_the_rest_of_the_file_intact(make_world):
    world = make_world("# my own note\nslouch_after = 5")
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("3")
    for label, row, saved in (
        ("Strict", "Sensitivity", "sensitivity = 1.35"),
        ("On", "In Do Not Disturb", "dnd = on"),
        ("Marimba", "", "sound = marimba"),
        ("Minimalist", "Theme", "theme = minimalist"),
        ("Off", "Run in tray", "tray = off"),
    ):
        screen.click(label, row_with=row)
        assert saved in world.config(), label
    assert "# my own note" in world.config() and "slouch_after = 5" in world.config()
    assert world.sounds() == ["jejeg-marimba.wav"]


def test_start_at_login(world):
    entry = world.home / ".config/autostart/jejeg.desktop"
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("3")
    screen.click("On", row_with="login")
    assert f'Exec="{world.jejeg}" run' in entry.read_text()
    screen.click("Off", row_with="login")
    assert not entry.exists()


def test_languages(world):
    screen = Terminal(world)
    assert screen.shows("UPRIGHT")
    screen.press("3")
    screen.click("Indonesia")
    assert "language = id" in world.config() and "3 Setelan" in screen.text() and "Bahasa" in screen.text()
    screen.press("1")
    assert screen.shows("TEGAK", "Kepala di posisi kalibrasi")
    world.scene("slouch")
    assert screen.shows("BUNGKUK", "selama 0:0")
    screen.press("q")
    assert "masih jalan".encode() in screen.raw and screen.exit_code() == 0


def test_language_follows_the_computer(make_world):
    world = make_world(language="auto", env={"LANG": "id_ID.UTF-8"})
    assert Terminal(world).shows("TEGAK", "1 Pantau")


def test_light_terminal_gets_other_colours(make_world):
    looks = []
    for light in (False, True):
        screen = Terminal(make_world(), light=light)
        assert screen.shows("UPRIGHT")
        looks.append({cell[1] for row in screen.cells() for cell in row})
    assert looks[0] != looks[1]
