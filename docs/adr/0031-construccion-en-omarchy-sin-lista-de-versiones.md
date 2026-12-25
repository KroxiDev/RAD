# 0031 · Construcción en Omarchy sin lista de versiones

**Aceptada el 2026-12-25.** Sustituye la lista cerrada de versiones de
[ADR 0023](0023-identidad-de-actualizacion-y-entorno-de-construccion.md) y
[ADR 0029](0029-construccion-en-omarchy-4-6-1.md).

Cada actualización de Omarchy obligaba a ampliar la lista antes de publicar,
aunque nada más cambiara. La versión de Omarchy no fija sus bibliotecas rolling,
así que la lista tampoco garantizaba compatibilidad.

Se admite construir en Omarchy 4.0.6 o cualquier versión posterior sobre x86-64.
El empaquetador compara los números de `VERSION_ID` en `/etc/os-release` y rechaza
otras distribuciones, versiones anteriores y valores que no tengan la forma
`X.Y.Z`. `build_base` registra el entorno real junto con las versiones de las
dependencias.

Los requisitos de instalación siguen saliendo del propio paquete: la glibc mínima
medida en los binarios y las dependencias que exige pacman. Los actualizadores
instalados comparan literalmente `base`, por lo que se mantienen el esquema 1 y la
identidad `omarchy-4.0.6`.

A cambio, una versión de Omarchy con cambios grandes ya no detiene la publicación
para revisarla. Esa revisión corresponde a quien publica.
