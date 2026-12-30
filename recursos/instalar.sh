#!/bin/sh
# Compila la shell y la instala en ~/.local/bin. Si ya estaba, la actualiza.
# Uso: recursos/instalar.sh [--quitar]
# Aquí se borra y se sobrescribe: sin HOME no se sigue, para que ninguna ruta acabe apuntando a otro sitio.
set -eu
casa="${HOME:?no hay HOME}"
bin="$casa/.local/bin/irishell"
if [ "${1:-}" = --quitar ]; then
    rm -f "$bin"
    echo "Quitada."
    exit
fi
cd "$(dirname "$0")/.."
cargo build --release
install -Dm755 target/release/irishell "$bin"
echo "Instalada en $bin"
if pgrep -x irishell >/dev/null; then
    echo "Está en marcha: la versión nueva se verá al volver a arrancarla."
fi
