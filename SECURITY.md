# Seguridad

## Versiones con soporte

Solo la última versión publicada recibe correcciones de seguridad.

## Cómo reportar un problema

**No abras un issue público.** Usa el reporte privado de GitHub:
pestaña **Security → Report a vulnerability** de este repositorio
(<https://github.com/JuniorMm22/nexo-file-manager/security/advisories/new>).

Incluye, si puedes:
- qué versión y qué distribución usas,
- los pasos para reproducirlo,
- qué impacto crees que tiene.

Recibirás respuesta en un plazo de 7 días. Cuando haya una corrección, se publicará una versión nueva y un aviso de seguridad con el crédito para quien lo reportó (si así lo desea).

## Qué hace Nexo para ser seguro

- No tiene telemetría ni se conecta a internet por su cuenta.
- Las acciones como administrador pasan siempre por polkit (`pkexec`), que pide tu contraseña; Nexo nunca la ve ni la guarda.
- Los paquetes se compilan en GitHub Actions a partir del código público, con `Cargo.lock` fijado (`--locked`), y cada versión publica `SHA256SUMS` y una atestación de procedencia firmada (`gh attestation verify`).
- Las dependencias se revisan en cada cambio con `cargo-deny` (vulnerabilidades de RustSec, licencias y orígenes) y Dependabot avisa de actualizaciones.
