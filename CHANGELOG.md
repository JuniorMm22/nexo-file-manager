# Cambios

Todos los cambios importantes de Nexo se anotan aquí.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen [Versionado Semántico](https://semver.org/lang/es/).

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

[1.0.0]: https://github.com/JuniorMm22/nexo-file-manager/releases/tag/v1.0.0
