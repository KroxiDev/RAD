# Modelo de dominio

Guía de relaciones y escenarios para quienes cambian RAD. Usa el vocabulario de
[CONTEXT.md](../CONTEXT.md) y conecta el modelo con código y pruebas existentes;
no introduce comportamiento nuevo. Los dueños y dependencias están en
[Arquitectura](architecture.md), la representación en [Formatos](formats.md) y
el contrato de observación en [API de clientes](client-api.md).

## Configuración, posiciones y entidades

```text
Configuración del deck
├── rejilla y ajustes del deck
├── permisos globales y ajustes no secretos de plugins
└── árbol de carpetas, con una carpeta principal
    └── posiciones vacías u ocupadas por un botón
        ├── nombre, apariencia, visual y permisos
        └── plan: acciones ordenadas, modo y gesto
```

La **posición es una relación**, no la identidad del botón. Mover un botón cambia
su ubicación; duplicarlo crea otro botón y otras acciones. Dos botones con el mismo
nombre siguen siendo entidades distintas. La tecla física se interpreta contra
la carpeta activa: no es un alias permanente de un botón.

La **carpeta no tiene nombre ni permisos propios**. El nombre presentado de una
carpeta hija procede de su botón de entrada, situado en el padre. Su botón de
retorno vive dentro de la hija. Entrada y retorno son botones protegidos de
navegación, no planes ordinarios a los que se agregan acciones. El árbol tiene una
sola raíz, sin ciclos; cada botón ocupa exactamente una posición. La especificación
completa de estas relaciones está en
[Formatos → Relaciones del árbol](formats.md#relaciones-del-árbol).

**Escenario límite:** mover el botón de entrada de una carpeta también cambia la
relación de esa carpeta con su padre; moverlo dentro de su propia descendencia
crearía un ciclo y se rechaza. Intercambiar posiciones ocupadas no autoriza a
desplazar el retorno a otra carpeta.

Mover un botón dentro de otra carpeta (`Edit::MoveIntoFolder`) no indica posición:
el dominio elige el primer hueco libre al aplicar la edición y nunca intercambia.
Conserva las identidades y, si es una entrada, su subárbol. Sin huecos se rechaza
con `FolderFull`. El retorno y los ciclos se rechazan igual que en `MoveButton`.
Si el botón ya está en esa carpeta, no hay cambio. Solo el editor puede pedirlo,
como cualquier movimiento entre carpetas.

Duplicar con reemplazo captura primero el botón fuente y después retira al
ocupante, incluida su carpeta y descendencia si es una entrada. Así se puede
pegar una tecla sobre la carpeta que la contiene. La copia recibe identidades
nuevas y el reemplazo completo se deshace en un paso; el retorno no se reemplaza.
Si la fuente abre una carpeta, se copia todo su subárbol con nuevas identidades,
padres y entradas reasignados y sus retornos. La captura previa permite copiar
una carpeta dentro de sí misma o sobre una descendiente sin ciclos ni pérdida
del contenido capturado. El límite de identidades vigentes se aplica al resultado:
si se supera, se rechaza la edición entera sin consumir identidades.

Fuentes: `FolderData`, `ButtonData`, `ActionData` y `Edit` en
[configuration.rs](../crates/rad-core/src/configuration.rs),
[ediciones](../crates/rad-core/src/configuration/edits.rs) y
[validación](../crates/rad-core/src/configuration/validation.rs).
Pruebas de referencia:
[configuration_invariants.rs](../crates/rad-core/tests/configuration_invariants.rs).

## Identidad, historial y copias

`EntityIdentity` distingue la procedencia de una entidad; `ShortId` es su referencia
abreviada por clase, como `b12`. El nombre visible y la posición no sustituyen a
ninguno. Deshacer restaura contenido, **no retrocede los contadores de asignación**.
Una entidad retirada puede seguir siendo necesaria para el historial o una copia
en curso; retirarla del contenido vigente no autoriza a reutilizar su identificador
para otra entidad.

**Escenario límite:** un destino que creó un botón y después lo deshizo puede verse
vacío, pero no es una instalación nunca editada. Al restaurar una copia extranjera
debe reservar ambos rangos y reasignar por encima de ellos, no adoptar los IDs como
si fuera nuevo. La restauración de la misma instalación, la adopción inicial y la
excepción estrecha de la raíz vacía tienen condiciones distintas en
[Política de restauración](formats.md#política-de-restauración).

Restaurar reemplaza la configuración y se puede deshacer; no fusiona decks, no
ejecuta acciones y no instala plugins. Una referencia a un plugin ausente conserva
configuración, pero no acredita que haya un ejecutable disponible.

Fuentes: [identity.rs](../crates/rad-core/src/identity.rs),
[restauración](../crates/rad-core/src/configuration/restore.rs) y
[ADR 0002](adr/0002-identidades-sobre-lo-vigente.md).
Pruebas de referencia:
[identity_counters.rs](../crates/rad-core/tests/identity_counters.rs) y
[portable_restore.rs](../crates/rad-core/tests/portable_restore.rs), en particular
`edited_then_undone_target_remaps_above_both_ranges_and_can_undo`.

## Ajustes, parámetros y secretos

Los ajustes no secretos de un plugin pertenecen a la configuración portable del
deck. No son una cuarta categoría junto a deck, máquina y editor, ni se confunden
con los parámetros de una acción o de un visual particular. Un cambio de idioma
es una preferencia del editor; usar el Stream Deck con RAD es un ajuste de la máquina;
cambiar brillo es configuración del deck. Para asignar un dato nuevo a su dueño,
usar [ADR 0005](adr/0005-tres-tipos-de-ajustes.md).

**Escenario límite:** al restaurar una copia en otro equipo se recuperan los ajustes
no secretos de OBS, pero no su contraseña ni su ejecutable. El permiso de restaurar
no concede confianza a código nativo ni convierte una referencia de distribución
en autorización para descargarlo. Ver
[Copias RADPKG](formats.md#copias-radpkg) y
[Confianza en plugins](adr/0009-confianza-en-plugins.md).

Prueba de referencia:
`imported_navigation_and_plugin_settings_remap_together` en
[portable_restore.rs](../crates/rad-core/tests/portable_restore.rs).

**Brillo ejecutado y guardado:** Brightness es un tipo de acción nativo, no un
ajuste de máquina ni un plugin. Su dirección pertenece al snapshot admitido; el
delta fijo se calcula sobre el brillo publicado vigente y se guarda mediante la
misma autoridad que las ediciones. El límite de 10–100 no apaga el deck: el reposo
sigue siendo otro estado. No se informa éxito antes de confirmar la persistencia
ni se repite el delta al reconciliar un resultado incierto. Véase
[ADR 0019](adr/0019-brightness-persistente-y-documento-v5.md).

## Permisos y origen

Los permisos de automatización distinguen consultar, modificar y ejecutar. Los
globales son la base del botón; la acción hereda del botón. Un conjunto local
propio **reemplaza el conjunto heredado**, no lo mezcla bit a bit; modificar o
ejecutar requieren consultar. La carpeta no agrega otra capa de permisos.

`Origin` clasifica las peticiones de editor y automatización. `Trigger` distingue
la activación física de la ejecución pedida por editor o automatización. Ninguno
es el origen de distribución de un plugin, y un campo del cliente no puede
concederse la procedencia del editor.

**Escenario límite:** una acción con permiso propio de consulta puede ser visible
aunque su botón esté oculto. Eso no autoriza a revelar el botón ni su identidad
como padre. La consulta de resultados usa permisos actuales, no los permisos que
se capturaron al admitir la ejecución.

Fuentes: [permissions.rs](../crates/rad-core/src/permissions.rs),
[consultas de Authority](../crates/rad-authority/src/queries.rs) y
[API de clientes](client-api.md#transporte-y-compatibilidad).
Pruebas de referencia: [permissions.rs](../crates/rad-core/tests/permissions.rs) y
[queries.rs](../crates/rad-authority/tests/queries.rs), especialmente
`child_override_visible_under_hidden_parent_and_hidden_get_is_not_found` y
`result_filters_current_c_not_snapshot_e_and_child_does_not_require_parent_c`.

## Gesto, admisión y ejecución

La entrada física produce candidatos; **admitir** valida el plan o la acción
pedida y captura su configuración. Una ejecución ya admitida no cambia de
parámetros porque se edite el botón después. El umbral físico se captura al
presionar, mientras que los parámetros se toman al admitir: esos momentos no son
intercambiables. Una petición de ejecución aceptada tampoco equivale a una acción
externa ya terminada.

El gesto se elige para el plan completo. Mantener exige acciones externas capaces
de recibir inicio y fin; CLI y «Probar» solicitan una ejecución ordinaria, no
simulan presionar y soltar. La semántica completa está en
[ADR 0015](adr/0015-gesto-del-plan-y-documento-v3.md).

**Escenario límite:** se mantiene una tecla y se navega a otra carpeta antes de
soltarla. La navegación termina el mantener en ese momento: el fin va a los inicios
enviados del plan original, con su captura original, nunca al botón que ahora
ocupa esa posición, y soltar después no produce otro fin. Los pasos que aún no
habían enviado su inicio se cancelan. El reposo y la desconexión también terminan
el mantener; despertar o reconectar no repiten los inicios.

La respuesta visual de la tecla física es estado transitorio de Authority: no se
guarda, no cambia la revisión de las vistas y no aparece en la API. El efecto de
presión pertenece al botón en su posición y termina si otro la ocupa. El aviso
de fallo pertenece a la identidad del botón. Solo las ejecuciones de origen
físico lo producen, una vez por ejecución. Hay como máximo 32 avisos y el que vence
antes cede su lugar. `Busy` no es un fallo. Al soltar un mantener, los inicios que aún
no se enviaron terminan con `job_canceled`, que conserva el resultado de la
ejecución sin generar un aviso. Con el almacenamiento sin confirmar, la pulsación
no se admite y también avisa. El símbolo de no disponible aparece al presionar un
botón [no disponible](#tecla-no-disponible-o-parcial) y reemplaza al aviso de fallo.
También pertenece a la identidad del botón, con el mismo límite de 32, y termina en
cuanto el botón deja de estar no disponible. El reposo y la desconexión descartan
los tres efectos.

Fuentes: [feedback.rs](../crates/rad-authority/src/feedback.rs), `Input` en [input.rs](../crates/rad-core/src/input.rs), `Snapshot` y
`Engine::admit` en [execution.rs](../crates/rad-core/src/execution.rs), y
[Authority](../crates/rad-authority/src/lib.rs).
Pruebas de referencia:
`hold_ignores_press_threshold_and_ends_original_binding_on_layout_change` y
`hold_cancellation_sends_one_end_and_wake_or_reconnect_never_replays_start` en
[input.rs](../crates/rad-core/tests/input.rs);
`release_cancels_future_sequential_starts_and_retains_original_snapshot_until_end` y
`native_sleep_ends_original_hold_and_cancels_its_unsent_steps` en
[gestures.rs](../crates/rad-authority/tests/gestures.rs); y
`physical_input_captures_threshold_but_parameters_only_at_admission` en
[runtime.rs](../crates/rad-authority/tests/runtime.rs).

## Reposo, visuales y estado observado

Son tres distinciones que evitan inferir efectos a partir de lo mostrado:

- **Reposo no es apagado de RAD.** La acción nativa `Sleep` («Suspender» en la
  interfaz) activa el mismo reposo que la inactividad, incluso con
  reposo automático desactivado. Conserva carpeta y brillo configurado; no
  suspende el equipo ni cancela los pasos restantes de su plan.
  La presión que despierta se consume hasta soltar, sin ejecutar su botón.
  Contrato: [ADR 0017](adr/0017-accion-nativa-sleep-y-documento-v4.md).
- **Visual no es acción.** Su tipo de visual puede pertenecer a un plugin distinto
  del de las acciones. Un visual no disponible no decide por sí solo si una
  ejecución se admite, y un proceso de plugin vivo no demuestra que su fuente siga
  observada. La vigencia vence si no se renueva desde el camino que observa la
  fuente.
  Un visual binario declara dos estados observados; la apariencia guarda hasta
  dos caras por identificador, cada una con su propio estilo del texto. Las caras
  pertenecen al tipo/plugin del visual actual: cambiarlo o pasar a Manual las
  elimina en la misma edición y deshacer las recupera; cambiar solo parámetros
  las conserva. El vínculo acción→visual simplifica la edición sin convertir
  pulsaciones en estado.
  Contratos: [ADR 0008](adr/0008-frescura-declarada.md) y
  [ADR 0021](adr/0021-estados-de-visuales-y-documento-v6.md) y
  [ADR 0022](adr/0022-estilo-del-texto-y-documento-v7.md).
- **Revisión visible no es revisión durable.** Navegación y ejecución pueden
  cambiar una vista sin guardar configuración. La revisión de un aviso invalida
  una consulta: no es un historial reproducible. Ante un resultado `Unknown`, el
  cliente relee; no repite automáticamente una acción.
  Contrato: [API de clientes](client-api.md#suscripción-sin-sondeo).

### Tecla no disponible o parcial

`Usability` resume qué haría una pulsación en este momento. Es presentación derivada:
no se guarda y la admisión no la consulta.

1. Si falta el ejecutor de alguna acción externa, el botón es `Unusable`, porque se
   rechaza el plan entero.
2. Si la fuente de su visual externo está disponible, es `Usable`.
3. Con la fuente no disponible, un paso está afectado si pertenece al mismo plugin que
   el visual. Las esperas no cuentan. Es `Unusable` si no hay pasos, si el primero de
   un plan secuencial está afectado o si lo están todos los de uno paralelo. En los
   demás casos es `Partial`.

Una fuente deja de estar disponible cuando el plugin informa `Unavailable`, o cuando
no hay suscripción, y ese valor se asienta. Authority conserva el último valor
asentado de cada botón mientras no cambie su tipo de visual, también fuera de la
carpeta activa. Una suscripción nueva lo reemplaza con su primera observación o tras
1 s. Un botón sin valor anterior cuenta como disponible.
Un dato vencido (`Stale`) o una imagen que no se pudo decodificar no apagan la tecla.

**Escenario límite:** «abrir OBS, esperar, cambiar de escena» con OBS cerrado es
`Partial`, porque el primer paso se ejecuta. El mismo plan sin el lanzador es
`Unusable`. Con apariencia manual es `Usable`, ya que RAD no observa la fuente.

Fuentes: [usability.rs](../crates/rad-authority/src/usability.rs),
[plugin_visuals.rs](../crates/rad-runtime/src/plugin_visuals.rs) y
[ADR 0032](adr/0032-teclas-no-disponibles-parciales-y-con-imagen-rota.md).

Pruebas de referencia de la sección:
`sleep_is_an_ordered_native_plan_step_and_does_not_stop_the_remaining_plan` y
`physical_sleep_preserves_folder_and_brightness_and_consumes_the_whole_wake_press`
en [runtime.rs](../crates/rad-authority/tests/runtime.rs);
`editor_view_revision_tracks_execution_and_selection_not_only_store_revision` en
[queries.rs](../crates/rad-authority/tests/queries.rs); y
[freshness_v1.rs](../crates/rad-plugin-host/tests/freshness_v1.rs).

Estas referencias identifican contratos existentes, no acreditan que sus pruebas
se hayan ejecutado al leer o editar este documento. Para validar un cambio, seguir
[Pruebas y validación](testing.md).

## Texto mostrado por una cara

El estilo pertenece a la cara: posición automática o elegida, tamaño, color y
barra. La resolución considera la imagen que realmente muestra, sea propia, del
estado, del plugin o un icono nativo. El nombre no cuenta como texto explícito.

En automático, una cara con imagen y sin texto muestra solo la imagen; con
imagen y texto, lo coloca abajo; sin imagen, lo centra. En la cara base se
conserva la prioridad del texto del plugin sobre el propio y, cuando no hay texto
ni imagen, el nombre como respaldo. Una cara de estado solo usa su texto propio,
sin recurrir al nombre ni al texto del plugin.

Si la imagen que debía mostrar la cara no se pudo cargar y no hay otra que la
reemplace, el texto identifica la tecla: se usa el resuelto, el propio o el nombre,
en ese orden y también con `hidden`.

La posición explícita `hidden` oculta todo el texto sin borrar el contenido
guardado. Tamaño y color afectan a cualquier texto resuelto. La barra solo se
dibuja cuando el texto está sobre una imagen; apagarla no añade contorno ni sombra.
Una cara nueva usa el estilo predeterminado, independiente de las demás.

Los botones de entrada y de retorno sin imagen ni visual externo muestran un icono
nativo y resuelven su texto con `resolve_navigation`: usan el texto propio o,
si falta, el nombre, y en automático lo colocan debajo del icono. El nombre con el
que se crea el retorno (`RETURN_NAME`) identifica una tecla sin personalizar:
solo se muestra si se eligió una posición visible. Un nombre distinto siempre
cuenta como elección del usuario. La regla se calcula al mostrar la tecla y no
cambia el documento guardado.

Fuentes: `TextStyle::resolve` y `TextStyle::resolve_navigation` en
[el dominio](../crates/rad-core/src/configuration/text_style.rs), su
[espejo de contrato](../crates/rad-api/src/text_style.rs), y
[ADR 0022](adr/0022-estilo-del-texto-y-documento-v7.md) y
[ADR 0030](adr/0030-teclas-de-navegacion-reconocibles.md).
