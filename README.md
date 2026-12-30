<div align="center">

# irishell

La shell del escritorio para Hyprland, en Rust + egui: barra, notificaciones, avisos, lanzador, portapapeles, menú de
energía y ajustes.

*A desktop shell for Hyprland: bar, notifications, popups, launcher, clipboard history, power menu and settings. The interface is
in Spanish.*

</div>

![La barra, una notificación y el lanzador de irishell con datos de ejemplo](recursos/captura.png)

Nació para ir sustituyendo por piezas a una shell hecha en [Quickshell](https://quickshell.org), y sabe convivir con ella
(ver [Convivir con Quickshell](#convivir-con-quickshell)), pero no la necesita. Funciona con cualquier número de monitores:
pone una barra en cada uno.

| pieza | qué trae |
|---|---|
| Barra | hora, música, accesos directos, espacios y chips |
| Notificaciones | las de las apps, con historial y no molestar |
| Avisos | volumen, micrófono, USB, Bluetooth, capturas… |
| Tarjetas | música, trabajos en marcha y uso de Claude |
| Bandeja del sistema | con sus menús |
| Lanzador | apps, ventanas, archivos, cuentas, emojis y temporizadores |
| Portapapeles | el historial de `cliphist`, con lo fijado |
| Menú de energía | bloquear, cerrar sesión, suspender, reiniciar y apagar |
| Ajustes | la barra, los avisos, las notificaciones, los atajos y los temas, sobre una miniatura del monitor |
| Capturas | las hace [irishot](https://github.com/bubblegaspi/irishot), que irishell solo llama |

## Lo que todavía no hace

Calendario, mezclador de volumen ni barra lateral.

## Instalar

    git clone https://github.com/bubblegaspi/irishell
    cd irishell
    recursos/instalar.sh            # en ~/.local/bin; --quitar para quitarla

Y en `hyprland.lua`, para que arranque con la sesión y con sus teclas y su desenfoque:

    hl.on("hyprland.start", function() hl.exec_cmd("$HOME/.local/bin/irishell") end)
    hl.bind("SUPER + R", hl.dsp.exec_cmd("$HOME/.local/bin/irishell launcher"))
    hl.bind("SUPER + V", hl.dsp.exec_cmd("$HOME/.local/bin/irishell clipboard"))
    hl.bind("SUPER + Escape", hl.dsp.exec_cmd("$HOME/.local/bin/irishell power"))
    hl.bind("SUPER + I", hl.dsp.exec_cmd("$HOME/.local/bin/irishell settings"))
    hl.layer_rule({ match = { namespace = "irishell-ajustes" }, blur = true, ignore_alpha = 0.3, animation = "fade" })
    hl.layer_rule({ match = { namespace = "irishell-portapapeles" }, blur = true, ignore_alpha = 0.3, animation = "fade" })
    hl.layer_rule({ match = { namespace = "irishell-telon" }, blur = true, ignore_alpha = 0.1, animation = "fade" })
    hl.layer_rule({ match = { namespace = "irishell-energia" }, animation = "fade" })

El portapapeles necesita además `hl.exec_cmd("wl-paste --watch cliphist store")` al arrancar.

Los datos de la barra y los avisos los da [watchles](https://github.com/bubblegaspi/watchles), que hay que instalar aparte
en `~/.local/bin` (o en el PATH); irishell lo arranca solo. Sin él quedan la hora, la música, los espacios, las
notificaciones, la bandeja, el lanzador, el portapapeles y el menú de energía.

### Hace falta

Hyprland y OpenGL ES; para compilar, Rust (con edición 2024). Probado en CachyOS con una gráfica NVIDIA. Todo lo demás es
opcional y solo falta lo suyo si no está:

| programa | para qué |
|---|---|
| `watchles` | volumen, micrófono, batería, red, CPU, GPU y los avisos |
| `irishot` | las capturas |
| `cliphist` y `wl-clipboard` | el portapapeles |
| `wtype` | pegar lo elegido |
| `fd` | buscar archivos en el lanzador |
| `qalc` (`libqalculate`) | las cuentas |
| `cava` | la onda de la música |
| `curl` | las carátulas de internet |
| `pactl` | subir y bajar el volumen |
| `checkupdates`, `yay`, `kitty` | las actualizaciones (Arch) |
| `lockles` o `hyprlock` | bloquear |
| `fc-match`, JetBrainsMono Nerd Font | letras y emojis que Inter no tiene, y la de ancho fijo |

## Ajustes

Todo es opcional y va en `~/.config/osd-settings.json`; vale al momento. Casi todo se cambia desde la [ventana de
ajustes](#ventana-de-ajustes), y también se puede escribir a mano.

```json
{
  "bar": {
    "style": "float",
    "layout": { "default": { "left": ["clock", "media"], "center": ["dock", "workspaces"], "right": ["volume", "tray"] } },
    "workspaces": { "DP-1": [1, 2, 3], "HDMI-A-1": [4, 5, 6] },
    "dock": [{ "id": "firefox", "name": "Firefox", "classes": ["firefox"] }]
  },
  "osd": { "position": "bottom" },
  "commands": { "themes": "~/bin/mis-temas", "gallery": "~/bin/mi-galeria" }
}
```

Los nombres de los monitores son los de `hyprctl monitors`. Sin `workspaces`, cada barra enseña los espacios que hay en su
monitor; `layout` admite un reparto por monitor además de `default`; sin `dock` no hay accesos hasta que se fijan desde el
lanzador. Los colores salen de `~/.cache/osd-theme/colors.json` si existe.

## Uso

    irishell                       la shell, hasta que se cierre la sesión
    irishell power [open|close]    el menú de energía; sin decir nada más, lo abre o lo cierra
    irishell launcher [open|close]  el lanzador, igual
    irishell clipboard [open|close]  el portapapeles, igual
    irishell settings [open|close]   los ajustes, igual; con bar, osd, notifications, dock o themes, por esa sección
    irishell capture [modo|close]  las capturas, que las hace irishot; sin decir nada más, abre o cierra su menú
    irishell notifications [open|close]
    irishell tray [open|close]     los paneles de la campana y de la bandeja del sistema, que bajan de su chip
    irishell theme next|prev       pone el tema siguiente o el anterior
    irishell osd '<json>'          enseña un aviso
    irishell notify '<json>'       enseña una notificación
    irishell status                cómo está, en JSON
    irishell quit                  cerrarla

Con `--dry`, las acciones del menú de energía, del lanzador y del portapapeles se apuntan pero no se hacen.

### Ventana de ajustes

En el centro del monitor. Arriba, las secciones (Barra, Avisos, Notificaciones, Atajos y Temas); debajo, una miniatura del
monitor en la que se pulsa la parte que se quiere cambiar, y a la derecha lo de esa parte. Todo se guarda y se ve al
momento.

- **Barra**: los elementos se arrastran entre izquierda, centro, derecha y «Ocultos», cada monitor con su reparto («Los
  demás» es el de los que no tienen uno propio); la forma, los detalles y los escritorios de cada monitor.
- **Avisos**: dónde salen (se pulsa un sitio o se arrastra el aviso), su tamaño y qué pasa a pantalla completa, en general
  y de cada uno por separado, con un botón para probarlo.
- **Notificaciones**: no molestar y sus horas, pantalla completa, agrupado y lo silenciado.
- **Atajos**: ordenar, quitar y añadir apps a la barra.
- **Temas**: pasar de tema y qué programas los ponen. Con Quickshell en marcha, un botón abre los suyos.

Se escribe para buscar un ajuste; Tab o ← → cambian de sección y Esc o un clic fuera la cierran. En un monitor pequeño se
encoge entera. La capa es `irishell-ajustes`.

### Menú de energía

Bloquear, cerrar sesión, suspender, reiniciar y apagar, y lo que lleva encendido el equipo. ← → o el ratón eligen, Enter
o un clic lo hacen, los números del 1 al 5 van directos y Esc o un clic fuera lo cierran. Menos bloquear, todo pide una
segunda pulsación antes de 3 segundos. Se cierra solo a los 15 segundos sin tocarlo.

### Lanzador

Una tarjeta en el centro del monitor. Sin escribir nada salen las apps que más usas y los últimos archivos. Al escribir
busca a la vez en las apps (con sus acciones), las ventanas abiertas y los archivos y carpetas de tu casa, sin importar
tildes ni mayúsculas, con iniciales y con una errata. Delante va la sección de lo que mejor casa, y lo que se elige otras
veces para lo mismo sube.

| se escribe | sale |
|---|---|
| `12*7`, `15% de 45990`, `3 km en millas` | el resultado, que Enter copia (con `qalc`) |
| `10m pizza`, `1h 30m`, `pomodoro` | un temporizador, que se ve en la barra |
| `#ff8800`, `rgb(255, 136, 0)` | el color en los dos formatos |
| `=` | una cuenta |
| `>` | una orden; con Mayús+Enter, en una terminal |
| `:` | emojis, que Enter pega |
| `?`, `?yt`, `?w`, `?gh` | buscar en Google, YouTube, Wikipedia o GitHub |
| `+` | apuntar una tarea o dar una por hecha (con Quickshell en marcha) |
| `/` | solo archivos y carpetas |

↑ ↓ (o Ctrl+P y Ctrl+N) eligen, Enter abre, Ctrl+1 a Ctrl+9 abren esa fila, Tab o el clic derecho enseñan qué más se
puede hacer, Ctrl+F fija la app en la barra, Ctrl+V pega y Esc o un clic fuera lo cierran. En un archivo, Ctrl+Enter abre
su carpeta y Mayús+Enter copia la ruta. Si una app ya está abierta, Enter va a su ventana.

Al escribir, la tarjeta se ensancha y a la derecha sale la vista previa de la fila elegida, con botones para lo que se
puede hacer con ella: de una app, dónde está abierta, cuánto se ha usado esta semana y, en Steam, Heroic y Prism, los
últimos juegos; de un archivo, la imagen, el principio del texto o lo que hay dentro; de una cuenta, las últimas
copiadas; y de un color, sus matices. El tiempo de uso y los juegos solo salen si la shell de Quickshell deja sus datos.

Los archivos se listan con `fd` al abrirlo, y se sueltan al cerrarlo. Lo que se usa queda en
`~/.cache/irishell-lanzador.json`.

### Portapapeles

Una tira abajo del monitor, con una tarjeta por cosa copiada y lo más nuevo delante, dibujada como lo que es: una imagen, un
color, un enlace con su página o el texto. La elegida se ensancha si tiene más que enseñar, y un texto sale entero, con sus
líneas. Se escribe para buscar, sin mirar tildes, y arriba se deja solo un tipo.

| tecla | qué hace |
|---|---|
| ← → (o ↑ ↓, Ctrl+P y Ctrl+N, la rueda), RePág y AvPág | elegir |
| Enter o un clic | copiar y pegar donde se estaba (en una terminal, con Ctrl+Mayús+V) |
| Mayús+Enter | solo copiar |
| Tab y Mayús+Tab | otro tipo |
| Ctrl+F | fijarlo o soltarlo: lo fijado va delante y «Limpiar todo» no lo toca |
| Ctrl+O | abrir el enlace |
| Supr | borrarlo |
| Ctrl+V | pegar en la búsqueda |
| Esc o un clic fuera | cerrar |

«Limpiar todo» pide una segunda pulsación antes de 3 segundos. El historial es el de [`cliphist`](https://github.com/sentriz/cliphist),
que se llena con `wl-paste --watch cliphist store` (en `hyprland.lua`). Lo fijado (`~/.local/share/quickshell-pins.json`) y
de qué app vino cada cosa (`~/.cache/osd-clipboard-meta.json`, sin lo copiado) se comparten con Quickshell si está;
con él en marcha lo apunta él. Las miniaturas quedan en `~/.cache/osd-clipboard`, una semana como mucho. `irishell status`
no dice nada de lo que hay dentro. La capa es `irishell-portapapeles`, y en `hyprland.lua` tiene que desenfocar y aparecer
con `fade`:

    hl.layer_rule({ match = { namespace = "irishell-portapapeles" }, blur = true, ignore_alpha = 0.3, animation = "fade" })

### Avisos

La tarjeta que sale un momento con lo que acaba de pasar: volumen, brillo, micrófono, salida de audio, Bloq Mayús y Bloq
Num, música, USB, Bluetooth, baterías, capturas, descargas, uso y temperatura, tema, temporizador, modo juego y Claude.

- Uno con el mismo `id` pone al día al que se ve. Otro distinto espera a que lleve 0,7 s (0,2 s si es algo que se está
  haciendo, como el volumen, que además pasa delante). Los críticos no esperan y se quedan todo su tiempo.
- La posición, el tamaño y qué se ve a pantalla completa salen de `~/.config/osd-settings.json`, en `osd`; valen al momento.
- Los que llevan algo detrás (una captura, una grabación, una carpeta) se pueden pulsar.

Al cambiar el volumen, las cifras del porcentaje que cambian ruedan: suben si sube y bajan si baja.

Los da `watchles`. Con una shell de Quickshell conectada los vigila ella: por el socket
(`$XDG_RUNTIME_DIR/irishell.sock`) dice `notices` una vez y después manda un aviso por línea, en JSON; `irishell` le devuelve
los que se pulsan. Si se cierra, a los 2,5 segundos pasa a darlos `irishell`. Los de brillo, modo juego, clips y apagado programado solo
los da quien conecte por el socket. Al pulsar el aviso de una captura se abre el editor de irishot, esté Quickshell o no. Un aviso es un objeto JSON con `text` y, si se quiere, `id`, `style`, `icon`, `subtitle`, `value`
(de 0 a 1), `timeout` y `level`. Para ver uno:

    irishell osd '{"style": "volume", "text": "Volumen", "subtitle": "Parlantes", "value": 0.4, "icon": "󰖀"}'

La música en barras necesita `cava`, y las carátulas de internet, `curl`.

### Temas

`irishell theme next` y `irishell theme prev` pasan al tema siguiente o al anterior con el programa que se diga en
`commands.themes`, que tiene que contestar a `gallery` con `{"current": "id", "themes": [{"id", "name", "palette"}]}` y
entender `cycle next` y `cycle prev`. Sin ninguno, la orden lo dice y no hace nada.

### Notificaciones

Las de las apps, arriba a la derecha. Una tarjeta por app, o por conversación si es un chat (Discord, WhatsApp, Telegram,
Instagram, Messenger y Slack), con la cara de quien escribe, el color y el logo de la app.

- Un clic la abre y la quita; el clic derecho o arrastrarla a la derecha, solo la quita. Con el ratón encima no se va, y se
  ve entera: el texto que no cabía, los mensajes de antes y, en los chats, un botón para silenciar esa conversación. Lo
  silenciado queda en `~/.config/osd-settings.json`.
- Si la app deja responder, se hace desde la tarjeta: Enter lo manda y Esc lo deja.
- Se ven hasta 5 tarjetas, 6 segundos cada una (hasta 12 si es un chat y el mensaje es largo). Las críticas se quedan.
- **Discord**: se entiende su formato (negritas, código, citas, enlaces, menciones, texto oculto, `:emojis:` y fechas) en
  vez de verse los símbolos. Los mensajes seguidos de un canal van juntos, con quién dijo cada uno, y las fotos, los audios,
  las encuestas, las pegatinas y las llamadas llevan su icono. No deja responder: su aplicación de Linux no lo ofrece.
- Los emojis y las letras que no tiene Inter se buscan entre las fuentes del equipo.

No salen, pero se guardan: con no molestar (menos las críticas), con algo a pantalla completa (se cambia en los ajustes), las de lo silenciado y las de Claude Code, que ya tienen su aviso.

#### La campana

Lo que ha llegado, por días y con una tarjeta por conversación o por app: las últimas 100, y como mucho de 30 días. El
número de una tarjeta la abre. Se escribe para buscar (en el título, el texto y la app, sin mirar tildes) y las fichas de
arriba dejan solo una app.

- Un clic va a la ventana de la app; con el botón central o la cruz se quita, y hay 7 segundos para deshacerlo.
- «Más tarde» la guarda y la vuelve a mandar dentro de una hora. «Silenciar» es para la app entera.
- No molestar se pone aquí, con el clic derecho en la campana o a unas horas fijas (`~/.config/osd-dnd.json`).
- Se cierra con Esc o al pulsar fuera.

El historial es un archivo que comparte con Quickshell (`~/.local/share/quickshell-notifications.json`): lo lee para la
pantalla de bloqueo, y lo sigue llevando él si `irishell` no está en marcha.

#### Quién las recibe

D-Bus solo se las da a un programa, y Quickshell no lo suelta hasta que se cierra. Al empezar la sesión se queda con ellas
`irishell`, y Quickshell no lo intenta si lo ve en marcha. Si ya las tenía él, las va pasando todas por la misma conexión que
los avisos, una por línea, y aquí se decide igual qué se hace; en cuanto se cierra, pasan a llegar directas. `owner` en
`irishell status` dice si llegan directas.

    {"notif": {"id": 1, "app": "discord", "title": "…", "body": "…", "icon": "…", "face": "…", "actions": [{"id": "default", "text": "Ver"}], "critical": false, "timeout": 0, "reply": false, "placeholder": ""}}
    {"notifFace": 1, "face": "/ruta.png"}      la imagen, si llega después
    {"notifClosed": 1}                         la app la ha cerrado
    {"dnd": true}                              no molestar, desde otro sitio
    {"panel": "notif"}                         abrir un panel: `notif` o `tray`

`irishell` dice cómo está (`{"notifs": {"own": false, "dnd": true}}`) y contesta con lo que se hace con cada una: `{"notif": 1, "do": "action", "action": "default"}`, o `reply` con `text`,
`mute` con `key` y `name`, `dismiss` y `expire`. Si se cierra `irishell`, las que tenía las vuelve a enseñar Quickshell. Para
ver una:

    irishell notify '{"app": "discord", "title": "Ana", "body": "Hola :wave: **¿vienes?**"}'

### Bandeja del sistema

La flecha de la barra abre la lista de los programas que hay en ella. Un clic despliega el menú de uno, con «Abrir» delante
y sus submenús dentro; el botón central hace lo que ese programa tenga para él. Si otro programa lleva ya la lista de la
bandeja (Quickshell, si empezó antes), se le pregunta a él.

### Barra

Una por monitor, de 33 px. A la izquierda, la hora y la música; en el centro, los accesos directos y los espacios; a la
derecha, los chips. Qué va en cada sitio, los espacios de cada monitor, los accesos y el estilo (`edge`, `float` o
`islands`) salen de `~/.config/osd-settings.json`, en `bar`; valen al momento.

| qué | clic | clic derecho | rueda |
|---|---|---|---|
| Hora | el calendario | otro formato | otro formato |
| Música | pausa o sigue | | canción anterior o siguiente |
| Acceso directo | va a su ventana, o abre la app; con el botón central, abre otra | | |
| Espacio | va a él | | el de al lado |
| Trabajos (grabación, temporizador, descarga…) | pararlo, pausarlo o abrirlo | cancelarlo | un minuto más o menos al temporizador |
| Claude | va a su ventana | | |
| Micrófono | lo silencia | | |
| Campana | las notificaciones | no molestar | |
| Volumen | lo silencia | el mezclador | sube o baja |
| Actualizaciones | las instala | | |
| Flecha | la bandeja | | |

Con el ratón encima sale lo que no cabe: la temperatura, la red, las baterías y, en los espacios y los accesos, sus
ventanas. Las de los espacios se ven en pequeño y en directo.

Lo que se enseña sale de aquí (`irishell status` lo dice en `bar.data`):

- Hyprland: los espacios y las ventanas. MPRIS: la música, también sus mandos.
- [`watchles`](https://github.com/bubblegaspi/watchles) `--barra`, que se arranca solo: el
  volumen, el micrófono, las baterías, el procesador, la gráfica, la red, Bloq Mayús, la grabación, las descargas y las
  sesiones de Claude. El volumen se cambia con `pactl`.
- Archivos de `~/.cache` que comparte con Quickshell: los temporizadores (`osd-timers.json`), las actualizaciones
  (`osd-updates.json`) y los límites de Claude (`osd-claude-usage.json`). Con Quickshell en marcha los temporizadores y las
  actualizaciones los lleva él; sin él, suenan, se paran y se preguntan (cada hora) desde aquí.

### Tarjetas

Con el ratón sobre la música, los trabajos o Claude sale su tarjeta. Las dos primeras se manejan, y siguen abiertas mientras
el ratón esté en el chip o en ellas.

- **Música**: la carátula, la canción y los mandos que admita el reproductor en una
  fila, y debajo lo que suena en una onda. El color de la onda llega hasta donde va la canción; se pulsa o se arrastra para ir
  a otro sitio.
- **Trabajos**: cada uno con lo que lleva y sus botones (parar, pausar, cancelar, abrir la carpeta o la terminal).
- **Claude**: los límites de 5 horas y de la semana, con una marca de por dónde va el tiempo, cómo ha ido la semana, a dónde
  llega a este ritmo y las sesiones abiertas. La semana se dibuja con lo que alguien apunte en `~/.local/share/quickshell-claude-usage.log`.

## Los hercios

Todo lo que se mueve se pinta una vez por cuadro del monitor en el que está, y es el monitor el que lo pide: a 240 Hz en uno y
a 144 en otro, y si cambia de modo, a los nuevos. Quieta no pinta nada. `irishell status` cuenta en `frames` los cuadros que
lleva cada ventana y en `time` los segundos, así que con dos lecturas salen los hercios de verdad.

Van a su aire las miniaturas de las ventanas (hasta 60 por segundo) y `cava`, que mide la música 60 veces por segundo; las
barras van de una medida a la siguiente en cada cuadro.

## Cómo está hecha

| archivo | qué hace |
|---|---|
| `shell.rs` | el cliente de Wayland: cada pieza dice qué ventanas quiere y aquí se abren, se cierran y se pintan |
| `energia.rs` | el menú de energía |
| `lanzador/` | el lanzador: qué sale, cómo se busca, lo que se ha usado y cómo se pinta |
| `portapapeles/` | el portapapeles: el historial y lo fijado, lo que se hace con cada cosa y cómo se pinta |
| `ajustes/` | la ventana de ajustes: lo que se lee y se escribe, y el dibujo |
| `aviso.rs`, `carta.rs`, `estilos.rs`, `rueda.rs` | los avisos: qué dicen y su cola, la tarjeta que se mueve y el aspecto de cada uno |
| `nota.rs`, `notas.rs` | las notificaciones: qué dice cada una, y las tarjetas |
| `bus.rs` | D-Bus: las notificaciones que mandan las apps y los iconos de la bandeja |
| `campana.rs`, `lista.rs` | lo que guarda la campana (historial, no molestar, más tarde) y su panel |
| `bandeja.rs` | el panel de la bandeja, con los menús |
| `barra.rs`, `chips.rs`, `espacios.rs`, `reloj.rs` | la barra: dónde va cada cosa y qué hace cada clic, los chips, los espacios y la hora |
| `globo.rs`, `miniaturas.rs` | lo que sale con el ratón encima, y las ventanas en pequeño |
| `tarjeta.rs`, `musica.rs`, `mandos.rs`, `plan.rs` | las tarjetas de la música, los trabajos y Claude, y las cuentas de sus límites |
| `temas.rs` | pasar al tema siguiente o al anterior |
| `saber.rs`, `trabajos.rs`, `novedades.rs`, `reproductor.rs` | lo que enseñan los chips: `watchles` y los archivos, los trabajos en marcha, las actualizaciones y la música |
| `escritorio.rs`, `entradas.rs` | los monitores, espacios y ventanas de Hyprland, y las apps instaladas (`.desktop`) |
| `apps.rs`, `marcas.rs` | las apps y las webs con tarjeta propia, y el formato de los textos, el de Discord incluido |
| `iconos.rs`, `fuentes.rs` | los iconos de las apps por su nombre, y las letras que no tiene Inter |
| `fotos.rs`, `espectro.rs` | las imágenes, que se leen en otro hilo, y lo que suena, con `cava` |
| `gl.rs` | OpenGL: un solo contexto y un solo pintor de egui para todas las ventanas |
| `zona.rs`, `animar.rs`, `color.rs` | dibujar y animar |
| `tema.rs` | los colores del escritorio (`~/.cache/osd-theme/colors.json`), que cambian en vivo |
| `orden.rs`, `hypr.rs`, `entrada.rs`, `campo.rs` | las órdenes de fuera, Hyprland, el teclado y el ratón, y donde se escribe |

## Convivir con Quickshell

Es opcional. Una shell de Quickshell puede conectarse al socket `$XDG_RUNTIME_DIR/irishell.sock` para pasarle los avisos y
las notificaciones que ya tenga, contarle qué panel suyo está abierto y atender el calendario y el mezclador. Dice `notices`
una vez y después manda una línea en JSON por cosa:

    {"bar": {"next": "10:00 Dentista", "panel": {"DP-1": "mixer"}, "jobs": null}}

## Licencia

MIT. Las letras de `assets/` tienen la suya, la SIL Open Font License (`assets/LICENCIA.txt`).
