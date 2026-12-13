# Cambios

Todos los cambios importantes de Nexo se anotan aquí.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen [Versionado Semántico](https://semver.org/lang/es/).

## [1.1.1] - 2026-12-13

### Seguridad
- El análisis de espacio ya no usa código `unsafe` al quitar un elemento (había un posible comportamiento indefinido).
- Windows: el portapapeles comprueba que Windows reservó la memoria y la libera si no acepta los datos.
- Windows: «Expulsar» solo acepta una letra de unidad antes de llamar a PowerShell.

### Corregido
- Windows: «Abrir como administrador» en la raíz de una unidad (por ejemplo `C:\`) abría la carpeta equivocada.
- Dependencias: `ab_glyph`, `owned_ttf_parser` y `serde` actualizadas (sus versiones anteriores fueron retiradas por sus autores).

## [1.1.0] - 2026-12-07

### Añadido
- **Versión para Windows 10 y 11 (64 bits)** con instalador `.msi`. En Windows se llama «Nexo»:
  - unidades (C:, D:, USB, red) con su nombre y espacio libre, y expulsar USB;
  - modo claro/oscuro y color de énfasis de Windows, y la fuente Segoe UI;
  - copiar y pegar compatible con el Explorador de Windows;
  - «Abrir con» de Windows, abrir como administrador con el aviso de Windows (UAC);
  - terminal integrada con PowerShell y F4 abre la Terminal de Windows;
  - carpetas de OneDrive, Google Drive para escritorio, Dropbox e iCloud;
  - carpetas compartidas de red (`smb://` o `\\servidor\carpeta`) y papelera de reciclaje;
  - la ventana se dibuja con DirectX y, si el equipo no puede, con OpenGL.
- Pruebas automáticas en Windows: compilar, abrir Nexo, instalar y desinstalar el `.msi`.

### Cambiado
- Lo que es distinto entre Linux y Windows quedó reunido en un solo módulo (`src/sys.rs`).

## [1.0.0] - 2026-12-07

Primera versión pública.

### Añadido
- Vistas Detalles e Iconos, orden natural, agrupación por tipo, extensión, fecha, tamaño o letra, y filtros por tipo y extensión.
- Casillas de selección, selección con rectángulo, pestañas y panel doble.
- Copiar, mover y borrar en segundo plano con manejo de conflictos, y deshacer (Ctrl+Z).
- Renombrado en la fila y renombrado masivo con vista previa.
- Comprimir y extraer archivos, papelera del sistema y «Abrir con…».
- Terminal integrada (F12), análisis de espacio, buscador de duplicados y etiquetas de colores.
- Vista previa de imágenes, PDF, texto, código, Markdown, CSV, archivos comprimidos y audio.
- Discos sin montar, cuentas en línea (gvfs), Google Drive con rclone y ubicaciones de red.
- Tema claro/oscuro y color de acento automáticos en GNOME, KDE Plasma, Cinnamon, XFCE y otros escritorios.
- Icono propio con versión clara y oscura que cambia con el tema.
- Paquetes .deb, .rpm, AppImage y .tar.gz para x86_64 y aarch64, PKGBUILD para el AUR y ebuild para Gentoo, compilados en GitHub Actions con sumas SHA-256 y atestación de procedencia.

### Seguridad
- Los programas (ELF y AppImage) ya no se ejecutan con doble clic: se pide confirmación, con aviso en rojo si el programa tiene extensión de archivo normal (por ejemplo «foto.jpg»).
- Las miniaturas de PDF y vídeo se generan en una carpeta privada (`~/.cache/nexo/tmp`, permisos 700) en vez de `/tmp`.
- Los nombres de archivo que empiezan con «-» ya no se pueden interpretar como opciones de `tar`, `7z` o `unrar`.
- Al extraer con `tar` no se conservan los dueños originales de los archivos.

[1.1.1]: https://github.com/JuniorMm22/nexo-file-manager/releases/tag/v1.1.1
[1.1.0]: https://github.com/JuniorMm22/nexo-file-manager/releases/tag/v1.1.0
[1.0.0]: https://github.com/JuniorMm22/nexo-file-manager/releases/tag/v1.0.0
