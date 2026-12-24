# Instrucciones de agentes

[AGENTS.md](../AGENTS.md) reúne las reglas de RAD, los permisos y los enlaces
por tarea. [CLAUDE.md](../CLAUDE.md) importa esa misma entrada.

- Mantener cada procedimiento en [skills/](skills/) y enlazarlo donde se necesita.
  Los adaptadores de [Codex](../.agents/skills/) y [Claude](../.claude/skills/)
  apuntan al procedimiento compartido.
- Crear un [rol](agents/) solo cuando necesite aislar contexto o permisos.
  Si cambia su ruta, actualizar el [adaptador de Claude](../.claude/agents/).
- Mantener la memoria entre sesiones, los índices y la configuración personal
  fuera del repositorio. Engram y CodeGraph son opcionales.

Los contratos del producto se documentan en su
[fuente técnica](../docs/documentation.md#ubicación-y-responsabilidad).
