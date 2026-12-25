# 0029 · Construcción en Omarchy 4.6.1

**Aceptada el 2026-12-15.** Amplía los entornos de construcción de
[ADR 0023](0023-identidad-de-actualizacion-y-entorno-de-construccion.md).
[ADR 0031](0031-construccion-en-omarchy-sin-lista-de-versiones.md) sustituye la lista
de versiones por un mínimo.

El entorno de construcción de RAD pasó a Omarchy 4.6.1. Para generar paquetes
en ese entorno se admite Omarchy 4.6.1 junto con 4.0.6 y 4.5.0 en x86-64.
El empaquetador comprueba la distribución y versión en `/etc/os-release`,
rechaza otras bases y registra el entorno real en `build_base`.

Los actualizadores instalados comparan literalmente `base`. Para que reconozcan
los paquetes se mantienen el esquema 1 y la identidad `omarchy-4.0.6`.
La ABI y las dependencias del paquete determinan los requisitos de instalación.
