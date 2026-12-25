# Contribuir a RAD

El [índice técnico](docs/README.md) reúne las guías por tarea. Antes de editar,
consultar el [alcance y los permisos](AGENTS.md) del proyecto. La tabla
[dónde vive cada cambio](docs/architecture.md#dónde-vive-cada-cambio) ayuda a
localizar el componente responsable.

## Entorno de desarrollo

RAD se desarrolla en Linux. La [aplicación](Cargo.toml) y los
[plugins](plugins/Cargo.toml) tienen workspaces Cargo separados, cada uno con
su lockfile. Usar una versión de Rust compatible con el `rust-version` de los
paquetes.

Los puntos de entrada son el [runtime](crates/rad-runtime/src/bin/rad-runtime.rs),
el [editor](crates/rad-editor/src/main.rs) y la [CLI](crates/rad-client/src/bin/rad-cli.rs).

Para compilar o probar, seguir la [guía de validación](docs/testing.md#validación-completa),
también para pruebas focales. Si falta una dependencia, informar el impedimento
antes de descargar o instalar nada.

Abrir el editor puede instalar recursos de escritorio, arrancar el servicio y
usar datos de la sesión. Para probar el checkout con un perfil aislado, seguir
[Probar a mano](docs/testing.md#probar-a-mano).

## Preparar la entrega

1. Actualizar la [documentación afectada](docs/documentation.md). Si cambia una
   API, un formato o el contrato de plugins, declarar su compatibilidad y
   actualizar tipos, vectores y referencia en la misma entrega.
2. [Revisar el cambio](.agentic/skills/code-review.md) y ejecutar las
   [comprobaciones correspondientes](docs/testing.md#elegir-la-comprobación)
   sobre el estado final.
3. Informar el alcance, los resultados y los pendientes. Para publicar, seguir
   el [flujo de Git y GitHub](AGENTS.md#git-y-github) con la autorización del usuario.
