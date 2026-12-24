# Revisión de cambios

Contrastar el resultado con los requisitos del encargo y las normas aplicables
de RAD. Si falta un criterio, indicar qué parte queda sin verificar.

## Delimitar el cambio

Elegir la comparación según el alcance solicitado, desde la raíz del repo.
Identificar las versiones por commit y distinguir los cambios locales.

| Alcance | Comando |
|---|---|
| Dos revisiones exactas | `git diff <base> <objetivo>` |
| Commits de una PR desde la divergencia | `git diff <base>...<objetivo>` |
| Solo el índice | `git diff --cached` |
| Solo cambios fuera del índice | `git diff` |
| Todos los cambios locales rastreados | `git diff HEAD` |

Para incluir commits y cambios locales desde la divergencia, usar el resultado
de `git merge-base <base> HEAD` en `git diff <ancestro>`. Si la revisión incluye
el árbol de trabajo, consultar también `git status --short --untracked-files=all`
y leer los archivos nuevos del alcance respetando los
[permisos](../../AGENTS.md#seguridad). Ante un diff vacío, comprobar base,
objetivo y rutas.

## Evaluar e informar

- Comprobar cada requisito, incluidas omisiones, cambios fuera del alcance y
  efectos sobre los contratos vigentes. Separar defectos introducidos por el
  cambio de problemas previos y mejoras opcionales.
- Contrastar la evidencia con la versión revisada. Ejecutar las
  [comprobaciones](../../docs/testing.md#elegir-la-comprobación) que correspondan
  si falta evidencia y están autorizadas.
- Informar primero los hallazgos con su ubicación, requisito o regla afectada
  y consecuencia concreta. Indicar el alcance revisado y las limitaciones,
  incluso si no hubo hallazgos.
