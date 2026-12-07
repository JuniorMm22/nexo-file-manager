# Cómo contribuir

¡Gracias por querer mejorar Nexo! Toda ayuda suma: reportar errores, proponer ideas, traducir o enviar código.

## Reportar un error o proponer una idea

Abre un [issue](https://github.com/JuniorMm22/nexo-file-manager/issues/new/choose) con la plantilla que corresponda. Para errores, incluye tu distribución, tu escritorio (GNOME, KDE…), la versión de Nexo (`nexo --version`) y los pasos para que ocurra.

## Enviar cambios

1. Haz un fork y crea una rama: `git switch -c mi-cambio`.
2. Compila y prueba:
   ```bash
   cargo fmt --all
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
3. Abre un pull request explicando qué cambia y por qué. Si cambia algo visible, agrega una captura.

## Reglas del proyecto

- El código y la interfaz están en español; los nombres en el código pueden estar en inglés.
- Nada de telemetría ni conexiones a internet que el usuario no haya pedido.
- No se agregan dependencias sin una buena razón; deben tener licencia compatible con GPL-3.0 (lo revisa `cargo-deny`).
- Al enviar un cambio aceptas que se publique bajo la licencia GPL-3.0-or-later del proyecto.
