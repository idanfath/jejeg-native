import asyncio
import json
import os
import pathlib
import sys

from dbus_fast import PropertyAccess, Variant
from dbus_fast.aio import MessageBus
from dbus_fast.service import ServiceInterface, dbus_property, method

folder = pathlib.Path(sys.argv[1])
scheme = int(sys.argv[2])


class Notifications(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.Notifications")
        self.last = 0
        self.log = open(folder / "notifications", "a", buffering=1)

    @method()
    def Notify(self, app: "s", replaces: "u", icon: "s", title: "s", body: "s", actions: "as", hints: "a{sv}", expires: "i") -> "u":
        self.last += 1
        urgency = hints["urgency"].value if "urgency" in hints else None
        self.log.write(json.dumps({"title": title, "body": body, "urgency": urgency}) + "\n")
        return replaces or self.last

    @method()
    def CloseNotification(self, number: "u"):
        self.log.write(json.dumps({"closed": number}) + "\n")


class Appearance(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.portal.Settings")

    @dbus_property(access=PropertyAccess.READ)
    def version(self) -> "u":
        return 2

    @method()
    def Read(self, namespace: "s", key: "s") -> "v":
        return Variant("v", Variant("u", scheme if key == "color-scheme" else 0))

    @method()
    def ReadOne(self, namespace: "s", key: "s") -> "v":
        return Variant("u", scheme if key == "color-scheme" else 0)

    @method()
    def ReadAll(self, namespaces: "as") -> "a{sa{sv}}":
        return {"org.freedesktop.appearance": {"color-scheme": Variant("u", scheme)}}


class LoginUser(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.login1.User")

    @dbus_property(access=PropertyAccess.READ)
    def Display(self) -> "(so)":
        return ["1", "/org/freedesktop/login1/session/_31"]


class LoginSession(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.login1.Session")
        self.locked = False

    @dbus_property(access=PropertyAccess.READ)
    def LockedHint(self) -> "b":
        return self.locked

    @method()
    def SetLockedHint(self, locked: "b"):
        self.locked = locked
        self.emit_properties_changed({"LockedHint": locked})


async def main():
    bus = await MessageBus(bus_address=os.environ["DBUS_SESSION_BUS_ADDRESS"]).connect()
    bus.export("/org/freedesktop/Notifications", Notifications())
    bus.export("/org/freedesktop/portal/desktop", Appearance())
    bus.export("/org/freedesktop/login1/user/self", LoginUser())
    bus.export("/org/freedesktop/login1/session/_31", LoginSession())
    for name in ("org.freedesktop.Notifications", "org.freedesktop.portal.Desktop", "org.freedesktop.login1"):
        await bus.request_name(name)
    (folder / "ready").touch()
    await bus.wait_for_disconnect()


asyncio.run(main())
