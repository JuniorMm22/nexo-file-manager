<p align="center">
  <img src="assets/icon-light.svg" width="112" alt="Icono de Nexo">
</p>

<h1 align="center">Nexo — Explorador de archivos</h1>

<p align="center">
  Gestor de archivos para Linux y Windows al estilo del Explorador de Windows 11, hecho en Rust.<br>
  Sigue solo el tema claro/oscuro y el color de acento de tu escritorio.
</p>

<p align="center">
  <a href="https://github.com/JuniorMm22/nexo-file-manager/actions/workflows/ci.yml"><img src="https://github.com/JuniorMm22/nexo-file-manager/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/JuniorMm22/nexo-file-manager/releases/latest"><img src="https://img.shields.io/github/v/release/JuniorMm22/nexo-file-manager?label=versi%C3%B3n" alt="Versión"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-GPL--3.0-blue" alt="Licencia GPL-3.0"></a>
</p>

<p align="center"><a href="#english">English below</a></p>

![Nexo en tema claro: vista de detalles agrupada por tipo, con vista previa de Markdown](docs/capturas/claro.png)

![Nexo en tema oscuro, con vista previa de una imagen](docs/capturas/oscuro.png)

## Qué trae

**Ver y organizar**
- Vista **Detalles** (nombre, extensión, tipo, tamaño, fechas, permisos) y vista **Iconos** con miniaturas
- **Ordenar** por cualquier columna, con orden natural (`foto2` antes que `foto10`)
- **Agrupar** por tipo, extensión, fecha (Hoy, Ayer, Esta semana…), tamaño o letra inicial; los grupos se contraen y tienen casilla para marcarlos enteros
- **Filtrar** por tipo (Imágenes, PDF, Código…) o por extensión
- Extensiones visibles en su propia columna, con colores
- **Cada carpeta recuerda su vista**: Descargas arranca agrupada por fecha; Imágenes y Vídeos en iconos

**Seleccionar y trabajar**
- **Casillas** en cada fila, como en Windows, más Ctrl+clic, Mayús+clic y selección con rectángulo
- **Pestañas** y **panel doble**, con «Copiar/Mover al otro panel»
- Copiar, cortar y pegar en segundo plano, con progreso, cancelar y pregunta si el archivo ya existe
- **Deshacer (Ctrl+Z)**: copiar, mover, renombrar, papelera, crear y comprimir
- **Renombrar en la fila** (F2) y **renombrado masivo** con vista previa (plantillas, buscar y reemplazar con regex, mayúsculas, extensión)
- **Comprimir** (.zip, .tar.gz) y **extraer** (zip, tar.*, 7z/rar si están instalados)
- **Abrir con…** cualquier aplicación, y «Usar siempre esta aplicación»
- **Arrastrar y soltar** entre carpetas, paneles, la barra lateral y otras apps
- Portapapeles compatible con Archivos (Nautilus) y Nemo

**Herramientas**
- **Terminal integrada** (F12): un shell real dentro del explorador, que sigue a la carpeta actual
- **Analizar espacio**: mapa por colores al estilo WizTree/TreeSize
- **Buscar duplicados** por contenido, no solo por nombre
- **Etiquetas de colores** con su sección en la barra lateral
- **Búsqueda** instantánea en la carpeta y en todas las subcarpetas, con comodines (`*.pdf`)
- **Vista previa**: imágenes, PDF, texto y código, Markdown con formato, CSV como tabla, contenido de .zip/.tar y audio
- **Propiedades** con tamaño real, permisos y «Permitir ejecutar como programa» (útil para AppImage)
- **Abrir/Editar como administrador** (con polkit), con marca roja en la ventana

**Integración con el sistema**
- Tema claro/oscuro y color de acento automáticos en GNOME, KDE Plasma, Cinnamon, XFCE, Budgie y otros (portal de freedesktop, con respaldo para cada escritorio)
- **Discos sin montar** en la barra lateral: un clic los monta (por ejemplo, la partición de otra distro)
- **Cuentas en línea**: OneDrive y Nextcloud de GNOME, **Google Drive con rclone**, carpetas sincronizadas (`~/OneDrive`, `~/Dropbox`) y ubicaciones de red (smb, sftp, ftp, WebDAV)
- Expulsar USB, papelera del sistema, detección de tu terminal favorita (F4)

## Privacidad

Nexo **no recopila, no envía y no guarda en internet ningún dato**. No tiene telemetría, estadísticas ni actualizaciones automáticas, y no se conecta a nada por su cuenta: las cuentas en línea las maneja tu sistema (gvfs) o rclone. Tu configuración (favoritos, pestañas, vistas y etiquetas) se queda en tu equipo, en `~/.config/nexo/`.

## Instalar

### Windows 10 y 11

Descarga **`Nexo-1.1.0-x64.msi`** desde **[Releases](https://github.com/JuniorMm22/nexo-file-manager/releases/latest)** y ábrelo. Queda en el menú Inicio como **Nexo** y se desinstala desde Configuración → Aplicaciones, como cualquier programa.

> El instalador todavía no tiene firma digital, así que Windows puede mostrar **«Windows protegió tu PC»**. Haz clic en **Más información → Ejecutar de todas formas**. Si quieres comprobar que el archivo es el original, compara su suma con `SHA256SUMS`:
> ```powershell
> Get-FileHash .\Nexo-1.1.0-x64.msi -Algorithm SHA256
> ```

En Windows, Nexo usa lo de Windows: sus unidades (C:, D:, USB), su modo oscuro y color de énfasis, el portapapeles del Explorador (puedes copiar en uno y pegar en el otro), su diálogo «Abrir con», el aviso de administrador (UAC), PowerShell en la terminal integrada y las carpetas de OneDrive, Google Drive para escritorio, Dropbox e iCloud. Las particiones de Linux sin montar y las cuentas en línea de GNOME son solo de la versión de Linux.

### Linux

Descarga el archivo para tu sistema desde **[Releases](https://github.com/JuniorMm22/nexo-file-manager/releases/latest)**. Hay versiones para **x86_64** (la mayoría de PC) y **aarch64** (ARM). Funciona en cualquier distribución con glibc 2.31 o más nueva (Ubuntu 20.04+, Debian 11+, Fedora 32+, openSUSE Leap 15.3+, Arch, Gentoo…).

| Distribución | Cómo instalar |
|---|---|
| **Ubuntu, Debian, Linux Mint, Zorin OS, Pop!_OS, elementary** | `sudo apt install ./nexo-file-manager_1.0.0-1_amd64.deb` |
| **Fedora, RHEL, AlmaLinux, Rocky** | `sudo dnf install ./nexo-file-manager-1.0.0-1.x86_64.rpm` |
| **openSUSE** (Tumbleweed y Leap) | `sudo zypper install --allow-unsigned-rpm ./nexo-file-manager-1.0.0-1.x86_64.rpm` |
| **Arch, Manjaro, EndeavourOS** | AUR: `yay -S nexo-file-manager-bin` (precompilado) o `yay -S nexo-file-manager` (compila desde el código). Mientras llega al AUR: `makepkg -si` dentro de [`packaging/aur/nexo-file-manager-bin`](packaging/aur/nexo-file-manager-bin) |
| **Gentoo** | ebuild en [`packaging/gentoo`](packaging/gentoo) (instrucciones abajo) |
| **Cualquier otra** | AppImage: `chmod +x Nexo-1.0.0-x86_64.AppImage && ./Nexo-1.0.0-x86_64.AppImage` |
| **Sin permisos de administrador** | `tar xzf nexo-1.0.0-linux-x86_64.tar.gz && cd nexo-1.0.0-linux-x86_64 && ./instalar.sh` |

En equipos ARM cambia `amd64`/`x86_64` por `arm64`/`aarch64` en los nombres.

Después aparece en el menú de aplicaciones como **«Explorador de archivos»**. Desde la terminal se abre con `nexo`.

### Verificar que la descarga es auténtica

Todos los archivos se compilan en los servidores de GitHub Actions a partir de este código: ninguno sale del computador de una persona. Puedes comprobarlo de dos formas:

```bash
# 1. Que el archivo no se dañó ni se cambió
sha256sum -c SHA256SUMS --ignore-missing

# 2. Que lo compiló este repositorio (requiere la herramienta gh de GitHub)
gh attestation verify nexo-file-manager_1.0.0-1_amd64.deb --repo JuniorMm22/nexo-file-manager
```

### Gentoo

```bash
sudo mkdir -p /var/db/repos/local/x11-misc
sudo cp -r packaging/gentoo/x11-misc/nexo-file-manager-bin /var/db/repos/local/x11-misc/
cd /var/db/repos/local/x11-misc/nexo-file-manager-bin && sudo ebuild nexo-file-manager-bin-1.0.0.ebuild manifest
sudo emerge --ask x11-misc/nexo-file-manager-bin
```
(Si no tienes un repositorio local, mira la [guía de Gentoo para crear uno](https://wiki.gentoo.org/wiki/Creating_an_ebuild_repository).)

### ¿Y Flatpak o Snap?

Se evaluaron y **no convienen** para un gestor de archivos como este. Flatpak y Snap encierran las apps en una caja de arena: la terminal integrada abriría un shell sin tus programas, y montar discos, abrir como administrador, «Abrir con…» y la papelera de otros discos dejarían de funcionar o quedarían a medias. Por eso los gestores de archivos de GNOME y KDE también se instalan como paquetes del sistema.

### Complementos opcionales

| Para | Debian/Ubuntu | Fedora | Arch | openSUSE |
|---|---|---|---|---|
| Vista previa de PDF | `poppler-utils` | `poppler-utils` | `poppler` | `poppler-tools` |
| Miniaturas de vídeo | `ffmpegthumbnailer` | `ffmpegthumbnailer` | `ffmpegthumbnailer` | `ffmpegthumbnailer` |
| Extraer .7z / .rar | `7zip` | `p7zip-plugins` | `7zip` | `7zip` |
| Montar discos | `udisks2` | `udisks2` | `udisks2` | `udisks2` |
| Cuentas en línea y red | `gvfs-backends` | `gvfs` | `gvfs` | `gvfs` |
| Google Drive | `rclone` | `rclone` | `rclone` | `rclone` |

## Google Drive

GNOME 50 quitó Google Drive de «Cuentas en línea», y KDE nunca lo tuvo. La forma más estable es **rclone**, que está en los repositorios de todas las distribuciones:

```bash
rclone config          # n (nuevo) → nombre: gdrive → tipo: drive → Enter en lo demás → inicia sesión en el navegador
mkdir -p ~/GoogleDrive
rclone mount gdrive: ~/GoogleDrive --vfs-cache-mode full --daemon
```

Nexo lo mostrará en «Cuentas en línea» como Google Drive. Para que se monte solo al iniciar sesión, agrega la última línea a las aplicaciones de inicio de tu escritorio.

## Atajos

| Tecla | Acción |
|---|---|
| Ctrl+C / X / V | Copiar / cortar / pegar |
| Ctrl+Z | Deshacer |
| Supr / Mayús+Supr | Papelera / eliminar permanentemente |
| F2 | Renombrar (masivo si hay varios) |
| Ctrl+Mayús+N | Nueva carpeta |
| Enter / Alt+Enter | Abrir / Propiedades |
| Retroceso, Alt+↑ | Subir un nivel |
| Alt+← / Alt+→ | Atrás / adelante |
| Ctrl+L | Escribir una ruta (acepta `~`, `smb://`, `sftp://`…) |
| Ctrl+F | Buscar |
| Ctrl+T / Ctrl+W / Ctrl+Tab | Pestañas |
| F3 / Tab | Panel doble / cambiar de panel |
| F4 | Abrir tu terminal aquí |
| F12 | Terminal integrada |
| F5 | Actualizar |
| Ctrl+1 / Ctrl+2 | Detalles / Iconos |
| Ctrl+A / Ctrl+I | Seleccionar todo / invertir |
| Ctrl+H | Mostrar archivos ocultos |

## Compilar desde el código

Necesitas Rust 1.89 o más nuevo ([rustup.rs](https://rustup.rs)) y un compilador de C:

```bash
# Debian/Ubuntu: sudo apt install build-essential   Fedora: sudo dnf install gcc
# Arch: sudo pacman -S base-devel                    openSUSE: sudo zypper install gcc
git clone https://github.com/JuniorMm22/nexo-file-manager.git
cd nexo-file-manager
cargo build --release --locked
./instalar.sh --compilar      # o pruébalo sin instalar: cargo run --release
```

Pruebas: `cargo test`. Para desinstalar lo instalado con `instalar.sh`: `./desinstalar.sh` (agrega `--todo` para borrar también la configuración).

En **Windows** necesitas Rust y las [herramientas de compilación de Visual Studio](https://visualstudio.microsoft.com/es/visual-cpp-build-tools/) (carga de trabajo «Desarrollo para el escritorio con C++»); luego `cargo build --release --locked`. El instalador se arma con [WiX 5](https://wixtoolset.org/): `wix build packaging\windows\nexo.wxs -arch x64 -d Version=1.1.0 -d Root=%CD% -o Nexo.msi`.

### Estructura del código

```
src/
  main.rs        arranque y ventana
  app/           interfaz
    mod.rs         estado general y ciclo principal
    teclado.rs     atajos de teclado y arrastrar y soltar
    barras.rs      pestañas, barra de herramientas, barra de estado y terminal
    lateral.rs     barra lateral: lugares, discos y cuentas
    vista_previa.rs
    paneles.rs     barra de direcciones, vista de detalles, iconos y menús
    acciones.rs    ejecución de acciones, deshacer y transferencias
    dialogos.rs    diálogos y avisos
    herramientas.rs  análisis de espacio y duplicados
  pane.rs        estado de cada panel: historial, selección, orden, grupos, filtros
  fsmodel.rs     lectura de carpetas, tipos de archivo, orden natural y búsqueda
  ops.rs         copiar, mover, borrar, comprimir, extraer, papelera
  online.rs      cuentas en línea (gvfs, rclone, carpetas sincronizadas)
  disks.rs       particiones sin montar (lsblk + udisksctl)
  term.rs        terminal integrada (pseudoterminal + emulador vt100)
  theme.rs       tema y color de acento del escritorio
  sys.rs         lo que cambia entre Linux y Windows (unidades, portapapeles, administrador…)
  apps.rs        «Abrir con…»
  tools.rs       análisis de espacio y duplicados
  thumbs.rs      miniaturas en segundo plano
  tags.rs, views.rs, config.rs, icon.rs
packaging/       lanzador, ficha AppStream, AppImage, AUR, Gentoo e instalador de Windows (.msi)
```

## Limitaciones conocidas

- «Eliminar permanentemente» no se puede deshacer (por eso pide confirmación).
- En la nube no se generan miniaturas (para no descargar todo) y las carpetas se actualizan cada 15 s.
- Las cuentas de OneDrive y Nextcloud se activan en las cuentas en línea del escritorio (GNOME); Nexo no inicia sesión por sí mismo.

## Contribuir y seguridad

- Ideas y errores: [Issues](https://github.com/JuniorMm22/nexo-file-manager/issues). Para enviar cambios, lee [CONTRIBUTING.md](CONTRIBUTING.md).
- Si encuentras un problema de seguridad, **no abras un issue público**: sigue [SECURITY.md](SECURITY.md).

## Licencia

Nexo es software libre bajo la [GNU General Public License v3.0 o posterior](LICENSE): puedes usarlo, estudiarlo, compartirlo y modificarlo, siempre que las versiones que distribuyas sigan siendo libres.

---

<a id="english"></a>

## English

**Nexo** is a file manager for Linux and Windows inspired by the Windows 11 File Explorer, written in Rust with egui. The interface is in Spanish.

- Details and icon views, natural sorting, grouping (type, extension, date, size, letter), filters and per-folder view memory
- Checkboxes, tabs, dual pane, background copy/move with conflict handling, undo, inline and bulk rename
- Integrated terminal (F12), disk usage treemap, duplicate finder, color tags, recursive search, rich preview
- Follows light/dark mode and accent color on GNOME, KDE Plasma, Cinnamon, XFCE and others; mounts unmounted partitions; GNOME online accounts, Google Drive via rclone, network locations
- **No telemetry and no network access of its own.** Settings stay in `~/.config/nexo/`

**Windows 10/11:** download `Nexo-<version>-x64.msi` from Releases (it is not code-signed yet, so SmartScreen may ask you to confirm). **Linux:** download the `.deb`, `.rpm`, AppImage or `.tar.gz` for x86_64 or aarch64 from [Releases](https://github.com/JuniorMm22/nexo-file-manager/releases/latest) (glibc 2.31+). Arch users can use the AUR packages `nexo-file-manager-bin` or `nexo-file-manager`; a Gentoo ebuild is in `packaging/gentoo`. Every release is built by GitHub Actions and ships `SHA256SUMS` plus build provenance attestations (`gh attestation verify <file> --repo JuniorMm22/nexo-file-manager`).

**Build:** Rust 1.89+, then `cargo build --release --locked`.

License: GPL-3.0-or-later.
