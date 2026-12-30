# irishell

La shell del escritorio para Hyprland, en Rust con egui, que va sustituyendo por piezas a la de Quickshell. Cómo está hecha y cómo se usa: `README.md`.

## Antes de cada commit

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
```

Los mensajes van en inglés, en imperativo y en una línea. Si cambia una orden o algo que se ve, se pone al día el
`README.md` en el mismo commit. Código, comentarios e interfaz, en español; las órdenes, en inglés.

## Reglas

- El aspecto y los tiempos son los de la pieza de Quickshell a la que sustituye, salvo que se pida otra cosa.
- Los nombres de capa (`osd`, `bar-pop`…) son los de Quickshell: de ellos dependen el desenfoque y el cristal de
  `hyprland.lua`. El menú de energía tiene los suyos (`irishell-telon` y
  `irishell-energia`), con una regla que los hace aparecer con `fade`: el desenfoque de detrás solo lo gradúa Hyprland.
  El portapapeles, igual: `irishell-portapapeles`, y los ajustes: `irishell-ajustes`.
- D-Bus no se toca en las pruebas de la sesión de verdad: en el Hyprland aparte, con otro `HOME` y otro `dbus-daemon`, que
  si no se mezclan con las notificaciones y el historial del usuario. `pruebas/bandeja.py` es un programa de mentira para la
  bandeja, y `pruebas/musica.py`, un reproductor.
- La barra lateral y los ajustes rápidos siguen en Quickshell hasta que se pida lo contrario.
- Nada de monitores, rutas ni programas de un equipo concreto en el código: eso va en `~/.config/osd-settings.json`.
- Sin nada en la pantalla no se gasta procesador: nada de mirar algo cada cierto tiempo si puede avisar.

## Probar

Siempre en un Hyprland aparte y con `--dry`, para que las acciones del menú de energía no se hagan de verdad:

```sh
pruebas/nido.sh /tmp/nv                    # ruta corta: las largas fallan
( . /tmp/nv/env; target/release/irishell --dry & sleep 1; target/release/irishell power; sleep 1; grim -o DP-3 /tmp/nv/1.png )
kill "$(cat /tmp/nv/pid)"
```

Lo que se mueva se prueba con un fondo detrás y con el desenfoque y las animaciones de `hyprland.lua`: sin ellos no se
ven los saltos. Ahí dentro `wtype` es seguro (comprobar antes que `$XDG_RUNTIME_DIR` es el del nido), y para mover el ratón hace falta un ratón virtual (como `pruebas/raton` de peekles). La memoria se mide en el
segundo arranque: en el primero el controlador de NVIDIA compila los sombreadores y gasta el doble.
