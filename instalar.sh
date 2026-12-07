#!/usr/bin/env bash
# Instala Nexo (Explorador de archivos) para tu usuario, sin sudo.
#   ./instalar.sh             usa el programa ya compilado de bin/
#   ./instalar.sh --compilar  lo compila desde el código con cargo
# Funciona en cualquier distribución: los archivos van a ~/.local
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
APP_ID="io.github.juniormm22.Nexo"
BIN="$HOME/.local/bin"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor/scalable/apps"
META="$HOME/.local/share/metainfo"
mkdir -p "$BIN" "$APPS" "$ICONS" "$META"

# 1. Programa
if [ "${1:-}" = "--compilar" ] || [ ! -x "$DIR/bin/nexo" ]; then
    if ! command -v cargo >/dev/null; then
        echo "No tienes Rust. Instálalo desde https://rustup.rs y vuelve a intentar."
        exit 1
    fi
    echo "Compilando (la primera vez tarda unos minutos)…"
    (cd "$DIR" && cargo build --release --locked)
    install -m 755 "$DIR/target/release/nexo" "$BIN/nexo"
else
    install -m 755 "$DIR/bin/nexo" "$BIN/nexo"
fi

# 2. Lanzador, ficha de la app e icono (versión clara u oscura según el tema actual)
sed "s|^Exec=nexo|Exec=$BIN/nexo|" "$DIR/packaging/$APP_ID.desktop" > "$APPS/$APP_ID.desktop"
install -m 644 "$DIR/packaging/$APP_ID.metainfo.xml" "$META/$APP_ID.metainfo.xml"
scheme="$(gsettings get org.gnome.desktop.interface color-scheme 2>/dev/null || true)"
if [ "$scheme" = "'prefer-dark'" ]; then
    install -m 644 "$DIR/assets/icon-dark.svg" "$ICONS/$APP_ID.svg"
else
    install -m 644 "$DIR/assets/icon-light.svg" "$ICONS/$APP_ID.svg"
fi
touch "$HOME/.local/share/icons/hicolor"
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" >/dev/null 2>&1 || true

echo "✔ Nexo instalado en $BIN/nexo"
echo "  Aparece en el menú de aplicaciones como «Explorador de archivos»."
case ":$PATH:" in
    *":$BIN:"*) ;;
    *) echo "  Nota: $BIN no está en tu PATH; para usar el comando «nexo» agrégalo en ~/.bashrc." ;;
esac

# 3. Gestor predeterminado (opcional)
if [ -t 0 ]; then
    read -r -p "¿Quieres que las carpetas se abran con Nexo por defecto? [s/N] " r
    if [[ "$r" =~ ^[sS]$ ]]; then
        xdg-mime default "$APP_ID.desktop" inode/directory
        echo "✔ Listo. Para volver al gestor de tu escritorio, ejecuta ./desinstalar.sh"
    fi
fi
