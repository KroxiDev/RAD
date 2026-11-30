# 0012 · Servicio gestionado por el editor

**Estado:** aceptada, 2026-10-20.

Hoy usar RAD exige lanzar el runtime desde una terminal con `--xl-exclusive`, y la
unidad systemd se instala a mano; el usuario nunca debería usar la terminal. La forma
soportada de ejecutar el runtime es un servicio systemd de usuario, gestionado por el
editor con tres operaciones internas y un solo interruptor visible:

- **instalar:** el editor instala la unidad cuando la necesita y la reescribe si una
  versión nueva de RAD la cambió;
- **arrancar:** si el runtime no está activo, el editor arranca la unidad, haya o no
  autoinicio;
- **autoinicio:** «Iniciar RAD con el equipo» es un ajuste de la máquina que solo
  habilita o deshabilita la unidad. Se activa junto con «Usar el Stream Deck con
  RAD» ([ADR 0006](0006-dispositivo-por-modelo.md)) y se puede desactivar.

Separar instalar de habilitar evita que, sin autoinicio, no haya unidad que arrancar.
Al cerrar el editor, el runtime sigue y el deck funciona.

## Migración del autoinicio y fallos parciales

Cambiar la sección `[Install]` de una unidad deja en su sitio los enlaces de
habilitación existentes. Para pasar del arranque temprano a la sesión gráfica,
el editor registra primero si había un enlace en `default.target.wants`. Conserva
esa intención entre arranques, porque `systemctl reenable` puede haber retirado
el enlace antiguo antes de fallar. La migración queda completa cuando el enlace
de `graphical-session.target.wants` existe y el antiguo ha desaparecido. Una
petición explícita de deshabilitar el autoinicio tiene prioridad. Si la migración
falla, el usuario recibe el aviso y puede seguir arrancando la unidad instalada.
[Gestión del servicio](../../crates/rad-editor/src/service.rs).

La publicación del ajuste de autoinicio sigue a la operación de systemd. Un
fallo puede dejar un enlace cambiado, incluso si el comando devolvió error.
El editor relee el ajuste observado en el runtime antes de corregir systemd.
Un cambio limitado al uso del deck solo necesita reconciliar el estado del
runtime. Si una unidad ya entró en fallo tras `start`, el editor lo informa,
aunque el comando haya devuelto éxito. [Ajustes de máquina](../../crates/rad-editor/src/app/machine.rs)
y [pruebas de servicio](../../crates/rad-editor/tests/service.rs).

## Disponibilidad del runtime

Con `Type=simple`, systemd daba por arrancado el runtime cuando el proceso aún
podía fallar al abrir la configuración. La pausa de 500 ms del editor retrasaba
los arranques rápidos y, si el arranque tardaba más, el editor podía mostrar un
fallo. La bandeja también podía aparecer antes de que RAD atendiera peticiones.

La unidad usa `Type=notify` y acepta `READY=1` del proceso principal. El runtime
lo envía una vez, justo antes de entrar en el bucle que atiende los sockets. Para
entonces ya abrió la configuración y preparó sus workers, o entró en recuperación
y puede responder a las consultas de ese modo. El editor puede conectar al volver
de `systemctl start`. La bandeja espera el mismo aviso por su orden de arranque.
El aviso se omite si falta `NOTIFY_SOCKET`. Si el envío falla, el runtime registra
la causa y sigue atendiendo. El runtime retira `NOTIFY_SOCKET` del entorno del
helper para que tampoco lo hereden las aplicaciones. [Notificador](../../crates/rad-runtime/src/lifecycle.rs),
[pruebas del entorno](../../crates/rad-runtime/tests/lifecycle.rs),
[pruebas de arranque](../../crates/rad-runtime/tests/exit_binary.rs) y
[ciclo de la bandeja](0016-presencia-de-escritorio.md).

El plazo de arranque de 8 s deja margen dentro de los 10 s que el editor concede
a `systemctl`, para que systemd comunique la causa del fallo. Al vencer, systemd
mata el proceso porque el runtime atiende SIGTERM al entrar en su bucle.
[Unidad](../../packaging/rad-runtime.service), [pruebas de directivas](../../crates/rad-runtime/tests/exit.rs)
y [límite del editor](../../crates/rad-editor/src/service.rs).

Reintentar desde el editor conservaría un plazo arbitrario. La activación por
socket trasladaría a systemd la creación de los sockets y cambiaría su coordinación
con el lock de instancia, que pertenece al runtime.
