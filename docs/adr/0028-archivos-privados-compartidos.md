# 0028 · Archivos privados pequeños con un solo dueño

**Estado** — Aceptada, 2026-11-29.

El editor y el runtime mantenían por separado el mismo protocolo para publicar
archivos privados pequeños. Una corrección de durabilidad debía llegar a ambos.
Se descartó la capa 0 porque se reserva a formatos y contratos puros, y
`rad-update` porque el subsistema de instalación ofrece otras garantías de
escritura al publicar permisos ([ADR 0018](0018-distribucion-y-actualizacion-de-la-instalacion.md)).

`rad-private-file` concentra la publicación atómica y la lectura acotada en un
adapter de capa 3 que usa solo la biblioteca estándar. Escribe en un temporal
exclusivo con modo 0600, sincroniza el archivo, reemplaza el destino y sincroniza
el directorio. Un error al sincronizar el directorio se comunica aunque el
reemplazo ya se haya publicado.

El editor puede depender de este adapter como excepción a la regla 4. Cada
proceso prepara sus directorios y elige las rutas, los formatos, los límites y
los mensajes de error de sus propios archivos. Así las garantías de E/S tienen
una sola implementación y una batería de pruebas común, y cada ajuste conserva
el dueño definido en el [ADR 0005](0005-tres-tipos-de-ajustes.md).
