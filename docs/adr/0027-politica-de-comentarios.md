# 0027 · Política de comentarios

**Estado** — Aceptada, 2026-11-29.

## Contexto

El trinquete de comentarios permite retirar texto y detecta cada incorporación.
Para revisar el texto existente y admitir una justificación nueva hace falta un
criterio común sobre qué información pertenece junto al código.

## Decisión

El código dice qué hace y cómo. Un comentario solo tiene cabida si expresa algo
que el código no puede decir y que solo cambiaría si cambiara el código de al lado.

### Comentarios permitidos

- Una justificación `SAFETY:` justo antes de cada `unsafe`.
- Una restricción externa que el código no puede expresar, con el nombre del
  sistema que la impone, como el kernel, egui, GLib, SQLite o systemd.
- Un invariante de orden o concurrencia que ni los tipos ni un test pueden fijar.
- Rustdoc de contrato en ítems que usa otro crate. Puede precisar garantías,
  errores, unidades o límites. Se le aplican las mismas prohibiciones.
- Directivas que consume una herramienta, como las de ShellCheck o los pins de
  versión de GitHub Actions.

### Comentarios prohibidos y destino del motivo

Se prohíben las tautologías y narraciones del código o del test, los descargos
que defienden la calidad o el alcance de una prueba y las excusas para un
workaround o una implementación deficiente. También se excluyen los datos
copiados de otra fuente (cifras derivadas, versiones o límites de otro módulo),
la historia y la procedencia que conserva Git, los TODO, los FIXME y el código
comentado. Se retira el comentario cuya afirmación haya quedado obsoleta.

La razón de diseño va a un ADR y la de UX a la [norma de UX](../ux.md). La deuda
se registra en un issue, los números se expresan con constantes con nombre y la
intención de una prueba va en su nombre o en el mensaje de la aserción.

## Motivo y aplicación

Mantener cada dato en su fuente evita que el texto sobreviva a la garantía que
describe. El [trinquete](../testing.md#comentarios) reconoce por su sintaxis y
ubicación la justificación `SAFETY:` ante `unsafe`, el pin de una Action y el
rustdoc de la API para autores de plugins. Cualquier otro comentario nuevo de
una categoría permitida requiere autorización explícita del usuario.
