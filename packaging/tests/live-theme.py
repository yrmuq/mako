"""Run under a private session bus and display with the installed package."""
import asyncio
import os
import signal as signals
import sys
import tempfile
from pathlib import Path

from dbus_next import Variant
from dbus_next.aio import MessageBus
from dbus_next.service import ServiceInterface, method, signal, dbus_property
from dbus_next.constants import PropertyAccess
from PIL import ImageGrab

APPEARANCE = "org.freedesktop.appearance"


class Settings(ServiceInterface):
    scheme = 2

    @method()
    def ReadAll(self, namespaces: 'as') -> 'a{sa{sv}}':
        return {APPEARANCE: {"color-scheme": Variant("u", self.scheme)}}

    @signal()
    def SettingChanged(self) -> 'ssv':
        return [APPEARANCE, "color-scheme", Variant("u", self.scheme)]


class Watcher(ServiceInterface):
    @dbus_property(access=PropertyAccess.READ)
    def IsStatusNotifierHostRegistered(self) -> "b":
        return True

    @method()
    def RegisterStatusNotifierItem(self, name: 's'):
        if not self.item.done():
            self.item.set_result(name)


async def main():
    bus = await MessageBus().connect()
    settings = Settings("org.freedesktop.portal.Settings")
    watcher = Watcher("org.kde.StatusNotifierWatcher")
    watcher.item = asyncio.get_running_loop().create_future()
    bus.export("/org/freedesktop/portal/desktop", settings)
    bus.export("/StatusNotifierWatcher", watcher)
    await bus.request_name("org.freedesktop.portal.Desktop")
    await bus.request_name("org.kde.StatusNotifierWatcher")
    # Keep the sandbox view of kdeglobals stale throughout both switches.
    globals_file = Path(os.environ["XDG_CONFIG_HOME"]) / "kdeglobals"
    globals_file.write_text("[Colors:Window]\nBackgroundNormal=239,240,241\n")
    process = await asyncio.create_subprocess_exec(*sys.argv[1:], "--background", start_new_session=True)
    try:
        name = await asyncio.wait_for(watcher.item, 15)
        path = "/StatusNotifierItem"
        obj = bus.get_proxy_object(name, path, await bus.introspect(name, path))
        item = obj.get_interface("org.kde.StatusNotifierItem")

        async def verify(dark, visible):
            scheme = 1 if dark else 2
            if settings.scheme != scheme:
                settings.scheme = scheme
                settings.SettingChanged()
            ink = bytes.fromhex("ffeceff3" if dark else "ff2a2e35")
            for _ in range(50):
                await asyncio.sleep(.1)
                pixels = (await item.get_icon_pixmap())[0][2]
                if ink not in pixels:
                    continue
                if visible:
                    image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
                    background = (32, 32, 32) if dark else (239, 240, 241)
                    if not any(rgb == background and n >= 1000 for n, rgb in image.getcolors(100000)):
                        continue
                print(f"Verified dark={dark}, panel open={visible}")
                return
            raise AssertionError(f"Stale appearance: dark={dark}, panel open={visible}")

        await verify(False, False)
        tooltip = await item.get_tool_tip()
        assert tooltip[2] == "mako dev" and tooltip[3], tooltip[2:]
        watcher.item = asyncio.get_running_loop().create_future()
        await bus.release_name("org.kde.StatusNotifierWatcher")
        await asyncio.sleep(.25)
        await bus.request_name("org.kde.StatusNotifierWatcher")
        assert await asyncio.wait_for(watcher.item, 5) == name
        print("Verified tray tooltip and registration after watcher restart")
        await verify(True, False)
        await item.call_activate(900, 600)
        await verify(True, True)
        await verify(False, True)
        await verify(True, True)
        await asyncio.sleep(2.2)
        await verify(True, True)
    finally:
        if process.returncode is None:
            os.killpg(process.pid, signals.SIGTERM)
        await process.wait()
        bus.disconnect()


with tempfile.TemporaryDirectory() as config:
    os.environ["XDG_CONFIG_HOME"] = config
    asyncio.run(asyncio.wait_for(main(), 45))
