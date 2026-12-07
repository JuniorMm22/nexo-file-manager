#!/usr/bin/env bash
# Quita Nexo de tu usuario (lo instalado con ./instalar.sh).
#   ./desinstalar.sh            deja tu configuración (favoritos, etiquetas, vistas)
#   ./desinstalar.sh --todo     también borra la configuración
set -u
APP_ID="io.github.juniormm22.Nexo"
if [ "$(xdg-mime query default inode/directory 2>/dev/null)" = "$APP_ID.desktop" ]; then
    # Se devuelve el gestor de archivos que traiga el escritorio
    for fm in org.gnome.Nautilus.desktop org.kde.dolphin.desktop thunar.desktop nemo.desktop caja.desktop pcmanfm.desktop; do
        if [ -f "/usr/share/applications/$fm" ]; then
            xdg-mime default "$fm" inode/directory
            echo "Las carpetas vuelven a abrirse con ${fm%.desktop}."
            break
        fi
    done
fi
rm -f "$HOME/.local/bin/nexo"
rm -f "$HOME/.local/share/applications/$APP_ID.desktop"
rm -f "$HOME/.local/share/icons/hicolor/scalable/apps/$APP_ID.svg"
rm -f "$HOME/.local/share/metainfo/$APP_ID.metainfo.xml"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1
if [ "${1:-}" = "--todo" ]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/nexo"
    echo "Configuración borrada."
fi
echo "✔ Nexo desinstalado."
