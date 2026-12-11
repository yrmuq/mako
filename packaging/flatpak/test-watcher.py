# SPDX-License-Identifier: GPL-3.0-only
"""Observe registration with a StatusNotifierWatcher on the isolated smoke-test bus."""
from pathlib import Path
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib


WATCHER = "org.kde.StatusNotifierWatcher"


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCHER, in_signature="s", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender):
        if service != sender or not service.startswith(":"):
            raise dbus.exceptions.DBusException("The sandbox did not register its unique name")
        with Path(sys.argv[1]).open("a") as registrations:
            registrations.write(f"{sender}\n")

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        if interface == WATCHER and name == "IsStatusNotifierHostRegistered":
            return dbus.Boolean(True)
        raise dbus.exceptions.DBusException("Unknown watcher property")


DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName(WATCHER, bus)
watcher = Watcher(name, "/StatusNotifierWatcher")
Path(sys.argv[2]).touch()
GLib.MainLoop().run()
