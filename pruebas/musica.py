#!/usr/bin/env python3
"""Un reproductor de mentira (MPRIS), con dos canciones. Apunta en la salida lo que se le pide."""
import sys
import time
import dbus, dbus.mainloop.glib, dbus.service
from gi.repository import GLib

RAIZ, SUENA, PROPS = "org.mpris.MediaPlayer2", "org.mpris.MediaPlayer2.Player", "org.freedesktop.DBus.Properties"
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
CANCIONES = [("Un título", "Alguien", 214), ("Otra canción", "Otra persona", 180)]
FOTOS = sys.argv[1:3]


def di(*a):
    print(*a, flush=True)


class Reproductor(dbus.service.Object):
    cual, suena, va, desde, azar, repite = 0, True, 60.0, time.time(), False, "None"

    def donde(self):
        return self.va + (time.time() - self.desde if self.suena else 0)

    def poner(self, va):
        self.va, self.desde = va, time.time()

    def todo(self):
        t, a, largo = CANCIONES[self.cual]
        m = {"mpris:trackid": dbus.ObjectPath(f"/c/{self.cual}"), "xesam:title": t, "xesam:artist": dbus.Array([a], signature="s"),
             "mpris:length": dbus.Int64(largo * 1000000)}
        if self.cual < len(FOTOS):
            m["mpris:artUrl"] = "file://" + FOTOS[self.cual]
        return {"PlaybackStatus": "Playing" if self.suena else "Paused", "Metadata": dbus.Dictionary(m, signature="sv"),
                "Position": dbus.Int64(self.donde() * 1000000), "Shuffle": self.azar, "LoopStatus": self.repite,
                **{k: True for k in ("CanSeek", "CanGoNext", "CanGoPrevious", "CanPlay", "CanPause", "CanControl")}}

    def cambia(self, *claves):
        self.PropertiesChanged(SUENA, {k: v for k, v in self.todo().items() if k in claves}, [])

    @dbus.service.signal(PROPS, signature="sa{sv}as")
    def PropertiesChanged(self, de, que, sin):
        pass

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        return self.todo()

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, _, que):
        return "Mentira" if que == "Identity" else self.todo()[que]

    @dbus.service.method(PROPS, in_signature="ssv")
    def Set(self, _, que, v):
        di("set", que, v)
        if que == "Shuffle":
            self.azar = bool(v)
        else:
            self.repite = str(v)
        self.cambia(que)

    @dbus.service.method(SUENA)
    def PlayPause(self):
        di("playpause")
        self.poner(self.donde())
        self.suena = not self.suena
        self.cambia("PlaybackStatus")

    def otra(self):
        # Como muchos: avisa de la canción antes de poner la posición a cero.
        self.cual = 1 - self.cual
        self.cambia("Metadata")
        GLib.timeout_add(200, self.poner, 0.0)

    @dbus.service.method(SUENA)
    def Next(self):
        di("next")
        self.otra()

    @dbus.service.method(SUENA)
    def Previous(self):
        di("previous")
        self.otra()

    @dbus.service.method(SUENA, in_signature="ox")
    def SetPosition(self, pista, a):
        di("setposition", pista, round(a / 1000000))
        self.poner(a / 1000000)
        self.Seeked(a)

    @dbus.service.signal(SUENA, signature="x")
    def Seeked(self, a):
        pass


nombre = dbus.service.BusName(RAIZ + ".mentira", bus)
r = Reproductor(bus, "/org/mpris/MediaPlayer2")
GLib.MainLoop().run()
