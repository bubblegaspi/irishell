#!/usr/bin/env python3
"""Un programa de mentira en la bandeja del sistema, con menú y submenú. Apunta en la salida lo que se le pide.
Por la entrada: «nombre X» le cambia el nombre, «salir» lo cierra."""
import sys
import dbus, dbus.mainloop.glib, dbus.service
from gi.repository import GLib

ITEM, MENU, PROPS = "org.kde.StatusNotifierItem", "com.canonical.dbusmenu", "org.freedesktop.DBus.Properties"
nombre = sys.argv[1] if len(sys.argv) > 1 else "Mentira"
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
vivo = {"check": True}


def di(*a):
    print(*a, flush=True)


class Item(dbus.service.Object):
    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, _):
        p = 8
        punto = [dbus.Struct((p, p, dbus.ByteArray(bytes([255, 230, 120, 40]) * p * p)), signature="iiay")]
        return {"Id": "mentira", "Title": nombre, "Status": "Active", "IconName": "", "Menu": dbus.ObjectPath("/Menu"),
                "IconPixmap": dbus.Array(punto, signature="(iiay)"), "ItemIsMenu": False,
                "ToolTip": dbus.Struct(("", dbus.Array([], signature="(iiay)"), nombre, ""), signature="sa(iiay)ss")}

    @dbus.service.method(ITEM, in_signature="ii")
    def Activate(self, x, y):
        di("activate")

    @dbus.service.method(ITEM, in_signature="ii")
    def SecondaryActivate(self, x, y):
        di("secondary")

    @dbus.service.signal(ITEM)
    def NewTitle(self):
        pass


def op(i, hijas=(), **k):
    return dbus.Struct((dbus.Int32(i), dbus.Dictionary({a.replace("_", "-"): b for a, b in k.items()}, signature="sv"),
                        dbus.Array(list(hijas), signature="v")), signature="ia{sv}av", variant_level=1)


class Menu(dbus.service.Object):
    @dbus.service.method(MENU, in_signature="i", out_signature="b")
    def AboutToShow(self, i):
        di("about", i)
        return False

    @dbus.service.method(MENU, in_signature="iias", out_signature="u(ia{sv}av)")
    def GetLayout(self, i, hondo, que):
        hijas = [op(1, label="_Mostrar ventana"), op(2, type="separator"),
                 op(3, label="Avisos", toggle_type="checkmark", toggle_state=dbus.Int32(vivo["check"])),
                 op(4, [op(41, label="En línea", toggle_type="radio", toggle_state=dbus.Int32(1)), op(42, label="Ausente")],
                    label="Estado", children_display="submenu"),
                 op(5, label="No se puede", enabled=False), op(6, label="Oculta", visible=False), op(7, label="Salir")]
        return dbus.UInt32(1), op(0, hijas)

    @dbus.service.method(MENU, in_signature="isvu")
    def Event(self, i, que, datos, ts):
        di("event", i, que)
        if i == 3:
            vivo["check"] = not vivo["check"]
            self.LayoutUpdated(2, 0)

    @dbus.service.signal(MENU, signature="ui")
    def LayoutUpdated(self, rev, padre):
        pass


item, menu = Item(bus, "/StatusNotifierItem"), Menu(bus, "/Menu")


def apuntar(dueno):
    if dueno:
        w = bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
        w.RegisterStatusNotifierItem(bus.get_unique_name(), dbus_interface="org.kde.StatusNotifierWatcher",
                                     reply_handler=lambda: di("apuntado"), error_handler=lambda e: di("error", e))


def orden(f, _):
    global nombre
    l = f.readline().strip()
    if l.startswith("nombre "):
        nombre = l[7:]
        item.NewTitle()
    elif l == "salir":
        bucle.quit()
    return True


bus.watch_name_owner("org.kde.StatusNotifierWatcher", apuntar)
GLib.io_add_watch(sys.stdin, GLib.IO_IN, orden)
bucle = GLib.MainLoop()
bucle.run()
