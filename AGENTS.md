# AGENTS.md — RAD · Rust Action Deck

El runtime es la única autoridad de configuración, ejecución y navegación y el
único dueño del Stream Deck. El editor y `rad-cli` son clientes del socket local.
Cada plugin activo corre en su propio proceso.

## Alcance

- Antes de editar, comprobar rama, `git status` y diff. Preservar cambios ajenos.
- Antes de hacer cambios, preguntar hasta aclarar el objetivo y el cómo.
  Preguntar también si falta un permiso o una decisión que cambie el resultado.
- Consultar el [roadmap](docs/roadmap.md) antes de abordar un pendiente.
  Los pendientes y los cambios fuera de la arquitectura aprobada requieren
  encargo explícito.
- Priorizar, en este orden, estabilidad, respuesta percibida, UX y ahorro marginal
  de recursos. Justificar optimizaciones con [mediciones](docs/performance.md).
- Mantener las interfaces acotadas, tratar los errores previstos y documentar
  los motivos que el código no explica.

## Procedimientos

Consultar según la tarea. Para orientarse, ver [Contribuir](CONTRIBUTING.md)
y el [índice técnico](docs/README.md).

- Dominio y terminología → [glosario](CONTEXT.md) y [modelo](docs/domain.md).
- Diseño o cambios de la base estable (dominio, autoridad, runtime, persistencia,
  contratos o alojamiento de plugins) → [arquitectura](docs/architecture.md)
  y ADR afectados. Contradecirlos requiere un ADR nuevo.
- Pantallas y textos del editor → [UX](docs/ux.md).
- Documentación → [estándar documental](docs/documentation.md). Para editar
  instrucciones, aplicar también el skill de escritura para agentes del entorno.
- Clasificar o retirar comentarios → [comentarios](.agentic/skills/delete-comment.md).
- Revisar cambios → [revisión](.agentic/skills/code-review.md).
- Seguir flujos, llamadas o impacto → [CodeGraph](.agentic/skills/usar-codegraph.md).
- Recuperar o guardar contexto → [Engram](.agentic/skills/usar-engram.md).
- Coordinar trabajo delegado → [orquestación](.agentic/skills/orquestar.md).

## Validación y tests

- Para compilar, probar o cerrar una entrega, aplicar la
  [comprobación correspondiente](docs/testing.md#elegir-la-comprobación).
- **Crear tests, incluso temporales, solo si el usuario pide expresamente
  tests nuevos o TDD.** Pedir una verificación no autoriza a crearlos.
  Aplicar [TDD](.agentic/skills/tdd.md) solo si se pide.
- Para añadir, modificar o retirar pruebas, seguir su
  [ciclo de vida](docs/testing.md#ciclo-de-vida-de-los-tests).
  Nunca omitir ni debilitar pruebas para que pasen.

## Git y GitHub

- En `KroxiDev/RAD`, crear la rama de trabajo desde `beta`. Usar Conventional
  Commits breves en inglés. Subir la rama y abrir PR a `beta`. Hacer merge
  cuando pase el check `gate`. Promover de `beta` a `main` solo para publicar
  una versión, por el mismo flujo.
- El push directo a `beta` o `main` requiere pedido explícito. Borrar ramas,
  reescribir historia, forzar un push, descartar cambios o configurar remotos
  requiere autorización explícita y específica.
- Usar `git` para el checkout y el MCP `github` para GitHub. Con checkout local,
  nunca escribir archivos en el remoto por MCP. Usar `gh` solo si falta conexión,
  falta la operación o falla el MCP, explicando el motivo.
- Publicar releases con título exacto `RAD X.Y.Z-Q` (versión y `pkgrel`) y cuerpo vacío.

## Seguridad

- Instalar herramientas, publicar o acceder a remotos requiere autorización.
  El repo es público. Excluir datos personales, rutas locales y secretos.
  Nunca leer ni mostrar tokens, claves ni archivos `.env`.
- No tocar, reiniciar, reconstruir, migrar ni detener otros proyectos sin
  aprobación explícita y específica. Usar la papelera para retirar archivos
  sin respaldo comprobado.
- Para probar el XL, exigir autorización y control exclusivo. Nunca permitir
  escrituras simultáneas de RAD y StreamController ni migrar o modificar datos
  de StreamController. [RAD no detecta otros programas](docs/adr/0006-dispositivo-por-modelo.md).
- Simular fallos en escenarios controlados, sin sondeos generales de sensores
  ni reproducción de bloqueos del driver.
