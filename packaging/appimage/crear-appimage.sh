#!/usr/bin/env bash
# Arma el AppImage de Nexo.
#   packaging/appimage/crear-appimage.sh <binario> <x86_64|aarch64> <versión> <carpeta-salida>
# Lo usa el flujo de publicación de GitHub; también se puede correr a mano.
set -euo pipefail

BIN="$1"
ARCH="$2"
VERSION="$3"
OUT="$(mkdir -p "$4" && cd "$4" && pwd)"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP_ID="io.github.juniormm22.Nexo"

# appimagetool fijado a una versión concreta (no «continuous»)
TOOL_VERSION="1.9.1"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

APPDIR="$TMP/Nexo.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/metainfo" "$APPDIR/usr/share/icons/hicolor/scalable/apps"

install -m 755 "$BIN" "$APPDIR/usr/bin/nexo"
install -m 644 "$ROOT/packaging/$APP_ID.desktop" "$APPDIR/usr/share/applications/$APP_ID.desktop"
install -m 644 "$ROOT/packaging/$APP_ID.metainfo.xml" "$APPDIR/usr/share/metainfo/$APP_ID.appdata.xml"
install -m 644 "$ROOT/assets/icon-light.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"

# Elementos que el formato AppImage exige en la raíz
cp "$APPDIR/usr/share/applications/$APP_ID.desktop" "$APPDIR/"
cp "$ROOT/assets/icon-light.svg" "$APPDIR/$APP_ID.svg"
ln -s "$APP_ID.svg" "$APPDIR/.DirIcon"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/nexo" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

desktop-file-validate "$APPDIR/$APP_ID.desktop"

curl -fsSL --proto '=https' --tlsv1.2 -o "$TMP/appimagetool" \
    "https://github.com/AppImage/appimagetool/releases/download/$TOOL_VERSION/appimagetool-$(uname -m).AppImage"
chmod +x "$TMP/appimagetool"

# Sin FUSE en los servidores de CI: la herramienta se extrae y se ejecuta
export APPIMAGE_EXTRACT_AND_RUN=1
ARCH="$ARCH" VERSION="$VERSION" "$TMP/appimagetool" --no-appstream \
    "$APPDIR" "$OUT/Nexo-$VERSION-$ARCH.AppImage"

echo "✔ $OUT/Nexo-$VERSION-$ARCH.AppImage"
