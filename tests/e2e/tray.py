from dbus_fast import Variant

from world import wait_for

ITEM = "org.kde.StatusNotifierItem"
MENU = "com.canonical.dbusmenu"


class Tray:
    def __init__(self, world):
        self.world = world
        self.name = f"{ITEM}-{world.background()}-1"
        assert wait_for(self._ready)

    def _ready(self):
        try:
            return self.title()
        except (AssertionError, OSError):
            return None

    def _property(self, name):
        return self.world.call(self.name, "/StatusNotifierItem", "org.freedesktop.DBus.Properties", "Get", "ss", ITEM, name)[0].value

    def title(self):
        return self._property("Title")

    def icon(self):
        return bytes(self._property("IconPixmap")[0][2])

    def activate(self):
        self.world.call(self.name, "/StatusNotifierItem", ITEM, "Activate", "ii", 0, 0)

    def menu(self):
        _, root = self.world.call(self.name, "/MenuBar", MENU, "GetLayout", "iias", 0, -1, [])
        entries = [child.value for child in root[2]]
        return [(number, properties["label"].value) for number, properties, _ in entries if "label" in properties]

    def labels(self):
        return [label for _, label in self.menu()]

    def choose(self, label):
        number = next(n for n, text in self.menu() if text == label)
        self.world.call(self.name, "/MenuBar", MENU, "Event", "isvu", number, "clicked", Variant("i", 0), 0)
