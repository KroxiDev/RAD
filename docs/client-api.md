# API local de clientes · versión 1

Referencia del contrato local para desarrolladores de clientes y agentes.
El [índice técnico](README.md) conecta dominio, arquitectura y formatos.

La definición estructural vive en [`rad-api`](../crates/rad-api/src/lib.rs): `Request`, `Operation`, las vistas,
`Response`, `ResponseData`, `Notice`, `NoticeKind`, `ErrorCode` y los códigos de salida. Es una capa pura:
no abre sockets ni depende del dominio. `rad-protocol` traduce hacia Authority;
el runtime compone los adapters. Nunca se aceptan identidades de origen del JSON.

## Transporte y compatibilidad

Sockets Unix privados `rad/editor.sock` y `rad/automation.sock` bajo el directorio
runtime del usuario. Cada frame lleva longitud u32 big-endian seguida de JSON UTF-8
(1–65536 bytes). Una conexión empieza con `hello`; v1 se conserva compatible con
los clientes de automatización y fixtures anteriores. No hay replay automático.

```json
{"v":1,"id":"1","op":"hello","args":{}}
```

La respuesta correlaciona `v`, `id`, `session_id`, `status`, `data`, `error`.
`status` es `ok`, `applied`, `admitted` o `error`. IDs y contadores se representan
como cadenas decimales para evitar pérdidas en consumidores JavaScript. El
`session_id` identifica un arranque; cambiarlo invalida todas las vistas previas.
Las capacidades de `hello` anuncian únicamente operaciones implementadas y
permitidas en ese endpoint.

`Request` enum usa `op` como discriminante y `args` como contenido. Los objetos de
configuración arbitrarios pertenecen al esquema de cada plugin; no son un setter
universal del runtime. La validación semántica y de permisos sigue en Authority.

## Vistas compuestas del editor

- `board {folder_id: null | string}`: carpeta solicitada o activa, `grid` descrita
  por el runtime, `keys` (vacías o entidad + apariencia + estado visual) y
  `view_revision`. No se infieren 32 teclas ni dimensiones en el cliente.
- `inspector {id: string}`: entidad, apariencia cuando corresponde, todas las
  acciones y configuración del plugin cuando existe, con una `view_revision`.
  Cada acción de plugin lleva en `parameters` sus parámetros guardados,
  `{schema_version, values}`. Valen `null` si no se pueden leer o si no caben en el
  presupuesto de la respuesta: nunca impiden abrir la tecla.
- `overview {}`: `storage`, `deck`, `plugins` que requieren atención,
  `last_restart`, `previous_exit` (opcional), carpeta activa, ajustes y permisos
  globales e historial.

`inspector` es exclusivo del editor. `get`, disponible en automatización, sigue
devolviendo `parameters: null` en las acciones de plugins; `plugin_configuration`
conserva sus permisos. El cambio usa un campo y una forma que v1 ya tenía: un editor
anterior decodifica la vista nueva, y uno nuevo muestra las acciones sin detalle si
el runtime devuelve `null`.

El editor obtiene los nombres de las opciones dinámicas con `options` por tipo y
contexto, sin operaciones nuevas. [`ActionDetails`](../crates/rad-editor/src/action_details.rs)
agrupa las acciones con la misma pregunta, envía una cada vez y guarda hasta 64
listas por sesión. Usa una conexión propia que se cierra tras cada respuesta, para no
retener una plaza ni la conexión de los formularios, y no pregunta con un formulario
abierto. Si una pregunta falla, descarta las demás de ese plugin. `options` puede
arrancar un plugin detenido, así que el editor solo pregunta a los que
`plugin_status` da por listos (`host: "ready"`). La carpeta visible ya mantiene
activos los plugins de sus teclas.

Cada proyección se construye sin ceder el actor ni hacer I/O entre componentes.
El cliente no debe mezclar silenciosamente board e inspector de revisiones
incompatibles: invalida/relee. Las imágenes se leen aparte (`media_read` o
`plugin_visual_read`); las vistas solo llevan referencias y metadatos.
Una vista que supera el presupuesto de respuesta de 48 KiB produce
`resource_exhausted`, nunca una vista truncada o parcialmente coherente.

`deck` distingue `disabled`, `connected`, `disconnected` e `inaccessible`.
`inaccessible` incluye el deck que el runtime no pudo iniciar: no termina por ello.
`storage` distingue `ready`, `uncertain`, `recovery_required`. El modo recuperación
de arranque es otra cosa: ver «Modo recuperación».
`last_restart` es `clean` o `recovered_previous` según la reconciliación de inicio.

`previous_exit` aparece en `overview` y en el `status` del Editor solo cuando el
arranque anterior terminó de forma inesperada (clase «inesperada» de
[ADR 0011](adr/0011-salidas-y-modo-recuperacion.md)); si no, el campo no existe.
Es `{code, at_unix_ms}`: `code` es un código estable, nunca prosa (`startup`,
`storage`, `transport`, `clock`, `protocol` o `panic`) y `at_unix_ms` los
milisegundos Unix del suceso, como cadena decimal. El runtime lo lee del archivo
privado `last-exit.json` de su directorio de datos y lo borra al arrancar: se
informa una vez, y un archivo ilegible se ignora. Las salidas limpias y las
bloqueantes no se registran; de ellas informa el estado de la unidad. Los
códigos de salida del proceso no forman parte de esta API: su tabla está en
`crates/rad-runtime/src/exit.rs`.

Los plugins instalados incompatibles aparecen una sola vez en `overview.plugins`
con `code: "needs_update"`, aunque no puedan registrarse ni ejecutarse. Su aparición
y desaparición invalidan Overview y Plugins; la vista conserva el límite de 48 KiB.

## Suscripción sin sondeo

El editor abre una **conexión dedicada** y solicita `subscribe {}`. Recibe primero
la respuesta correlacionada y después frames de aviso independientes:

```json
{"v":1,"session_id":"00000000000000000000000000000001","kind":"board","revision":"12"}
```

`kind` es `board`, `inspector`, `overview`, `catalog`, `dependencies`, `execution`
o `plugins`. Board incluye cambios de visuales, vigencia y `usability`; execution invalida el
resultado de ejecución observado; plugins invalida el estado administrativo.
Se emite un aviso inicial por tipo para cerrar la carrera suscribir/leer.
`revision` del aviso es una época de invalidación, no una revisión durable ni un
log: solo importa la igualdad, puede coalescer y no debe usarse para replay.

Transport conserva el último pendiente por tipo, con un espacio fijo de ocho
claves y payload máximo de 4096 bytes; hay siete tipos públicos. Un frame empezado
no se sustituye. La salida RPC conserva sus límites de 16 frames y 1 MiB; un
peer que no consume un frame empezado sigue sujeto al plazo de escritura de dos
segundos. Una suscripción quieta no expira por ausencia de peticiones.

`Client::subscribe` consume la conexión. `Subscription::recv` bloquea al worker
sin timeout periódico. `Subscription::cancellation` permite detenerlo con shutdown
y una bandera compartida, incluso si quedan frames buffered. El worker llama al
wake de la GUI al recibir aviso o resultado. Nunca se comparte esta lectura con
la lectura RPC síncrona. Tras una desconexión se abre una sesión nueva y se releen
vistas; no se repiten órdenes anteriores.

## Resultados inciertos y errores

`not_applied` asegura que la mutación no se aplicó. `unknown` significa que el
cliente no puede asegurar el resultado: vuelve a leer el estado o consulta el
resultado de ejecución conocido. **No se reintenta la acción automáticamente.**
Solo una nueva decisión del usuario puede repetirla. Los errores conservan código
y causa técnica; el editor traduce códigos con su catálogo, no usa prosa del servidor.

## Modo recuperación

Si el runtime no puede abrir la configuración (ADR 0011) no sale: conserva el lock de
instancia y los sockets, no toma el deck ni lanza plugins, y solo atiende lo siguiente.
El editor nunca escribe la configuración por su cuenta.

- `hello` se responde igual (mismos `limits`) con solo las operaciones de recuperación:
  Editor `hello`, `recovery`, `recovery_reset`, `transfer_begin`, `transfer_write`,
  `transfer_finish`, `transfer_drop`, `restore_commit`; Automation `hello`.
- `recovery {}` (solo Editor; Automation recibe `permission_denied`) devuelve
  `{cause, actions, detail:{code, counters_read}}`.

| `cause` | Cuándo | `detail.code` | `actions` |
|---|---|---|---|
| `unreadable` | La base no tiene ninguna revisión válida | `corrupt`, `invalid` | `restore`, `reset`, `details` |
| `newer_version` | La escribió una versión más nueva de RAD | `unsupported_version` | `details` |
| `unsafe_folder` | La carpeta de datos o `state.sqlite3` no es privado y propio (ni enlace) | `unsafe_directory`, `unsafe_database_file` | `details` |

  `counters_read` es `true` si se pudieron leer los contadores de identidad del archivo
  dañado (solo se intenta con `unreadable`).
- `recovery_reset {confirm}` (solo Editor; mutación) es «Empezar de nuevo». Sin
  `confirm: true` responde `confirmation_required`; con una causa distinta de
  `unreadable`, `operation_not_allowed`; si falla antes de reemplazar la base,
  `storage_error` y sigue en recuperación (ambos `not_applied`). Si tiene éxito responde
  `applied` con `{changed, revision}`: el archivo dañado queda como
  `state.sqlite3.damaged-<ms>` (con sus sidecars), la configuración nueva no reutiliza los
  IDs que se pudieron leer, y el runtime pasa a modo normal **en el mismo proceso**. Las
  conexiones abiertas siguen sirviendo: el editor relee sus vistas.
- Todo lo demás, en ambos endpoints, responde `recovery_required` (`not_applied` si es una
  mutación). En modo normal `recovery` y `recovery_reset` no se anuncian ni se atienden.
- `restore` es «Restaurar una copia» y solo existe con `unreadable`. Se sube el paquete con
  las operaciones de siempre (`transfer_begin {kind:"restore"}`, `transfer_write`,
  `transfer_finish` → `restore_prepared` con su resumen, `transfer_drop`) y se confirma con
  `restore_commit {transfer_id, confirm_replace:true}`. Una operación a la vez: la siguiente
  espera en la cola. Esas operaciones con una causa distinta de `unreadable`, o
  `transfer_begin` con un `kind` distinto de `restore`, responden `operation_not_allowed`
  (`not_applied`; no se crea nada en la carpeta de datos); `transfer_read` y `media_read` siguen en
  `recovery_required`. `restore_commit` sin `confirm_replace: true` responde
  `confirmation_required`; una copia que no se puede aceptar, `invalid_request`; si falla
  antes de reemplazar la base, `storage_error` y sigue en recuperación (todos
  `not_applied`). Si tiene éxito responde `applied` con `{changed, revision}` como
  `recovery_reset`: el archivo dañado queda como `state.sqlite3.damaged-<ms>`, la base nueva
  contiene la copia y el runtime pasa a modo normal en el mismo proceso. La base nueva
  siempre es de la instalación del archivo dañado (una aleatoria si no se pudo leer) y
  nunca adopta el token de la copia: una copia **de esta instalación** conserva sus IDs y
  los contadores del archivo dañado quedan reservados (lo que se cree después no choca con
  ninguno); una copia **de otra** instalación se remapea como en una restauración normal
  (ADR 0003), o se adopta tal cual si no se pudo leer ningún contador.

## Acción nativa Sleep

`add_action {button_id, type:"sleep", parameters:null}` añade un paso nativo sin
parámetros; objetos de parámetros de otros tipos se rechazan como
`invalid_request` (`not_applied`). `get` e `inspector` lo proyectan con
`type:"sleep"` y `parameters:null`. Existe desde documento v4 (ADR 0017), se copia
y entra en el historial como cualquier acción. No depende de un plugin.

`run {id}` desde CLI o «Probar», y la entrada física, pasan por la misma admisión
con permisos vigentes y snapshot. Authority completa el paso localmente como
satisfactorio al activar exactamente el reposo de inactividad; no crea un trabajo
externo ni cambia configuración o navegación. No garantiza recepción física si
el deck está ausente. Los siguientes pasos del plan siguen normalmente. Admite
`press` y `long_press`, no `hold`. Funciona con `sleep_ms:"0"`.

Soltar la tecla que activó Sleep no despierta. Una nueva presión de cualquier
tecla despierta y se consume hasta su liberación, sin ejecutar acciones; restaura
el brillo configurado y conserva la carpeta activa. Reposar termina los Hold
originales como el reposo automático.

`get_section` de apariencia añade el item tipado `native_icon` solo cuando existe
el visual nativo; conserva los tres items anteriores y su orden.
Las apariencias compuestas del editor pueden incluir `native_icon:"sleep"`, enum tipado de
presentación, cuando la tecla contiene esta acción y no tiene imagen ni visual
externo. El texto propio y su colocación se conservan. El campo se omite para las
apariencias anteriores, preservando sus vectores v1; el cliente nuevo admite su
ausencia. Un cliente anterior con DTO cerrado necesita actualizarse para mostrar
esa apariencia nueva. Los contratos de automatización de las acciones anteriores,
el framing y JSON CLI siguen en v1.

## Acción nativa Brightness

`add_action {button_id, type:"brightness", parameters:{direction:"increase"}}`
añade una acción nativa; `direction` solo admite `increase` o `decrease`.
`get`, `inspector` y el catálogo conservan el tipo `brightness`; los parámetros
no tienen cantidad, paso ni porcentaje objetivo. Una dirección ausente o
desconocida, o campos adicionales, se rechazan antes de admitir la edición.
El icono nativo opcional añade `brightness` al enum de presentación; no desplaza
una imagen propia ni un visual externo. Un cliente cerrado anterior necesita
actualizarse para interpretar las variantes nuevas.

La admisión y los permisos son los ordinarios. El paso guarda el brillo publicado
vigente más o menos diez puntos porcentuales, limitado a 10–100, y publica las
vistas afectadas solo después de la confirmación durable. Llegar al extremo es
éxito sin otra escritura ni revisión. Un resultado incierto se reconcilia sin
volver a sumar o restar. El editor refleja cambios externos en Ajustes sin
descartar modificaciones pendientes del usuario. No navega ni cambia el reposo.
Se admiten `press` y `long_press`, no `hold`.

La acción existe desde documento v5 (el escritor actual es v7); los envelopes SQLite/RADPKG y el
framing de clientes conservan sus versiones. Los ajustes nuevos validan
`brightness_percent` en 10–100; las importaciones históricas conservan el resto
del contenido y elevan valores válidos 0–9 a 10. Contrato y motivos:
[ADR 0019](adr/0019-brightness-persistente-y-documento-v5.md).

## CLI JSON y salida de proceso

La versión de JSON/exit codes es `rad_api::CLI_VERSION = 1`; el campo
`cli_version: 1` identifica esa versión, independientemente de `v` (API local). `--json` emite un objeto por respuesta y un salto de
línea. Las claves del envelope anterior se conservan; el detalle técnico e IDs
son intencionales para automatización.

| Salida | Significado |
|---|---|
| 0 | éxito/admitida/aplicada |
| 2 | argumentos, protocolo, configuración o cursor inválidos |
| 3 | permisos u operación no permitida |
| 4 | entidad o resultado inexistente/expirado |
| 5 | capacidad, ocupado o servicio/ejecutor no disponible |
| 6 | acción fallida o vencida |
| 7 | almacenamiento |
| 8 | resultado incierto, desconexión u otro fallo técnico |
| 9 | venció la espera del cliente, sin cancelar la ejecución |

`Unknown` tiene prioridad sobre cualquier otro mapeo. El contrato no garantiza
hardware real ni compatibilidad con todas las distribuciones por pasar tests
sintéticos.

## Definición única del contrato

`rad-api` es la única definición del contrato de clientes.
[`rad-protocol`](../crates/rad-protocol/src/lib.rs) convierte la
petición validada a `rad_api::Request` y despacha sus variantes. `rad-wire`
conserva framing y límites de JSON, no respuestas de aplicación.
[`rad-client`](../crates/rad-client/src/connection.rs) usa
[`Response::decode_value`](../crates/rad-api/src/response.rs), que decodifica
[`ResponseData`](../crates/rad-api/src/response_data.rs) según la operación
correlacionada; una lista vacía no determina el tipo de página.

`PluginRetry` y `PluginLog` se anuncian solo en el endpoint del editor; sus
handlers no reinstalan ni ejecutan acciones. Véanse las precondiciones abajo.

## Ajustes y contrato publicado de plugins

Operaciones exclusivas del editor:

- `plugin_manifest {plugin_id}` devuelve `plugin_id` y `document`: el manifiesto
  completo del contrato de plugins separado, incluyendo capacidades, recursos,
  gestos y esquema de ajustes. Los consumidores usan
  `rad_plugin_contract::Manifest`; `rad-api` no duplica ese manifiesto.
- `plugin_settings {plugin_id}` devuelve `plugin_id`, `encoding: "hex"` y `hex`
  (cadena o null). La lectura preserva bytes opacos incluso sin paquete instalado
  o con un esquema incompatible; no devuelve credenciales.
- `set_plugin_settings {plugin_id, parameters}` guarda parámetros tipados
  `{schema_version, values}` o retira el valor si `parameters` es null. La
  autoridad revalida el esquema publicado en su turno antes de persistir; el
  dominio conserva bytes opacos, historial, deshacer y copias. No se sobrescriben datos
  incompatibles al abrir un formulario. Los campos de ajustes con opciones
  dinámicas no soportadas quedan en solo lectura: no se inventa una consulta de
  opciones de acción para resolverlos.

`FieldEdit::Gesture` selecciona `press`, `hold` o `long_press` para un botón.
Las vistas del botón llevan `gesture`; el catálogo de acciones lleva `gestures`.
`long_press_threshold_ms` se representa como cadena decimal en ajustes.

Una ejecución `hold` conserva el estado `running` mientras el control sigue
retenido o su `End` está pendiente. El TTL ordinario del resultado comienza tras
la liberación. La liberación envía `End` al mismo trabajo; su fallo se refleja en
el resultado original y cambia el aviso `execution`. No se crea ni se repite otra
ejecución para compensarlo. Los clientes releen ese resultado al invalidarse.

### Administración de plugins

`plugin_admin` es exclusiva del editor (otro origen recibe `permission_denied`) y es
una mutación: un rechazo lleva `outcome: not_applied`.

| Campo | Uso |
|---|---|
| `operation` | `install`, `update`, `reinstall`, `rollback` o `uninstall` |
| `plugin_id` | obligatorio salvo en `install` |
| `source` | enlace público de GitHub (repositorio o release); obligatorio en `install`, `update` y `reinstall`, y prohibido en el resto |
| `trusted` | debe ser `true` cuando hay `source`; si no, `confirmation_required` |
| `replaces_source` | solo en `update` y `reinstall`: el origen registrado que el usuario vio y confirmó |

La respuesta es `{operation_id, state: "preparing"}`: la petición se admite y el
trabajo sigue en segundo plano. El resultado se lee en `plugin_status`
(`state`, `operation_id`, `error` e `items`, con el `source` registrado de cada
plugin); el aviso `plugins` indica cuándo releerlo. Solo corre una operación a la vez.
Mientras descarga un paquete de tamaño conocido, `progress` dice el porcentaje
recibido (0–100); cada porcentaje nuevo produce un aviso `plugins`.

Rechazos de la petición, sin descargar nada: `invalid_request` (combinación de
campos no válida, incluido `replaces_source` fuera de `update` y `reinstall`),
`confirmation_required`, `resource_exhausted` (otra operación en curso),
`plugin_in_use`, `plugin_residual`, `publication_pending` y `source_changed`.
Los fallos de la operación ya admitida aparecen en `plugin_status.error`:
`invalid_source`, `invalid_package`, `incompatible_plugin`, `network`, `deadline`,
`io`, `cancelled`, `plugin_already_installed`, `plugin_mismatch`,
`plugin_same_version`, `plugin_failed` y `recovery_required`.

**Origen.** El origen de un plugin es el `owner/repo` de GitHub de su enlace, sin
distinguir mayúsculas; otro tag o release del mismo repositorio no es otro origen.
Si un `update` o `reinstall` pide otro `owner/repo` que el registrado, el runtime
lo rechaza con `source_changed` sin descargar, salvo que `replaces_source`
identifique ese mismo origen registrado. El rechazo lleva en `details` las dos
direcciones canónicas:

```json
{"code":"source_changed","details":{"registered":"https://github.com/owner/repo","requested":"https://github.com/otro/repo/releases/tag/v2"}}
```

El cliente muestra ambos orígenes y, si el usuario confirma, repite la petición con
`replaces_source` igual a `registered`. Si el origen registrado cambió entretanto,
`replaces_source` ya no coincide y vuelve `source_changed` con el origen vigente.
Tras aplicarse, el nuevo origen queda registrado. Un plugin sin origen registrado
no pide confirmación y registra el nuevo.

### Reintento y diagnóstico de plugins

`plugin_retry {plugin_id}` es exclusivo del editor y explícito. `can_retry` solo
lo habilita para la misma selección fallida, después de recoger el proceso
(reap) y sin trabajo administrativo o residual pendiente. Limpia la marca de
arranque ya intentado de esa selección y retira su registro terminal del Host.
La demanda normal puede entonces lanzarla de nuevo; no descarga ni reinstala
paquetes, no repite acciones y conserva configuración y credenciales. Un reintento
no disponible se rechaza, no se sustituye por una consulta. `has_settings` indica
que un manifest registrado ofrece ajustes.

`plugin_log {plugin_id}` es una lectura exclusiva del editor. Devuelve
`{plugin_id, lines}` desde la captura de stderr del Host, ya saneada y acotada.
No inicia el plugin ni cambia el registro; la respuesta queda por debajo de
48 KiB, incluidos escapes JSON y envelope. En Ajustes → Plugins, «Ver registro»
en la ficha de un plugin pide únicamente el registro de ese plugin. Un paquete
conservado con diagnóstico `incompatible_plugin` carece de manifest registrado.
El editor omite el acceso porque la petición devolvería `not_found`.

«Información del plugin» muestra el origen registrado. En la ficha de un plugin
compatible, el editor solicita `PluginManifest` para consultar los recursos al
pulsar «Recursos declarados». El catálogo y los ajustes del plugin también pueden
solicitarlo. La ficha muestra hasta cinco recursos del enum canónico y aclara
que son informativos y no conceden permisos. El editor conserva esa metadata
por plugin y versión seleccionada y la invalida ante avisos de plugins o
reconexión, sin sondeo.

## Registro reciente del runtime

`runtime_log {}` es una lectura exclusiva del editor de los eventos recientes
del runtime ([ADR 0011](adr/0011-salidas-y-modo-recuperacion.md)). Se solicita
desde Ajustes → Aplicación → Ver registro. Devuelve
`{entries:[{seq, at_unix_ms, code, subject?}], dropped}`, del más antiguo al más
nuevo, con todos los enteros como cadenas decimales. No es una mutación ni
consume entradas: consultar de nuevo devuelve las mismas más las posteriores
que sigan retenidas. Automation recibe `permission_denied`.

- El runtime conserva los últimos 128 eventos del proceso; descarta los anteriores
  y los cuenta en `dropped`. `seq` aumenta uno por evento y no se reutiliza, así
  que un hueco entre lecturas indica entradas descartadas. Un reinicio comienza
  un registro nuevo; `previous_exit` informa sobre el proceso anterior.
- `code` es un conjunto cerrado de nombres estables `snake_case`, nunca prosa;
  el editor redacta los textos. `subject`, cuando existe, es un identificador de
  hasta 128 bytes (ID de plugin o motivo de salida), nunca datos de un fallo.
- Los eventos son cambios de estado y fallos contenidos, no tráfico: no hay uno
  por petición ni tecla. Cada evento deja también una línea en stderr (journald):
  `rad-runtime: <code>[ <subject>]`.
- Las 128 entradas caben dentro de 48 KiB.

| Código | `subject` | Significado |
|---|---|---|
| `started` | | El runtime comenzó a atender. |
| `previous_exit` | motivo | El proceso anterior terminó inesperadamente (`startup`, `storage`, `transport`, `clock`, `protocol`, `panic`). |
| `shutdown_requested` | | Se pidió una parada limpia (SIGTERM o SIGINT). |
| `deck_connected`, `deck_disconnected` | | El deck apareció o se desconectó. |
| `deck_inaccessible` | | El deck está presente, pero no se puede usar. |
| `deck_spawn_failed` | | No se pudo iniciar el deck; el runtime atiende sin él. |
| `plugin_failed` | ID de plugin | Un plugin terminó sin que se le pidiera. |
| `plugin_io_unregistrable` | ID de plugin | No se pudieron observar los pipes del plugin y se lo detuvo. |
| `launcher_lost` | | El helper del lanzador terminó o no se pudo observar. |
| `storage_uncertain`, `storage_recovery_required`, `storage_ready` | | Cambió el estado de almacenamiento. |
| `display_clock_overflow` | | Se desbordó el reloj de inactividad del deck; deja de entrar en reposo automático. |
| `response_refused`, `response_unknown_request`, `response_dropped` | | Una respuesta era demasiado grande o vacía, su petición ya no existía o ni siquiera se pudo enviar el error genérico. |
| `response_unbuildable` | | No se pudo construir la respuesta de una petición resuelta; el cliente recibió un error genérico, nunca «no aplicado» para un cambio. |
| `plugin_response_invalid`, `catalog_response_invalid` | | Un plugin o el lanzador respondió algo que no se puede decodificar; esa petición recibió un error. |
| `notice_dropped` | | No se pudo encolar un aviso; el siguiente permite recuperarlo. |
| `connection_failed` | cantidad | Conexiones no aceptadas (cerradas, o pendientes mientras faltan descriptores), informadas como máximo una vez por minuto con el total desde el informe anterior. |
| `machine_settings_unreadable` | | No se pudo leer `machine.json`; se usan defaults y el archivo queda intacto. |
| `export_failed` | | No se pudo preparar el snapshot de exportación; la petición recibió un error y se devolvió su lease. |
| `recovery_mode` | causa | El runtime no pudo abrir la configuración y entró en recuperación (`unreadable`, `newer_version`, `unsafe_folder`). |
| `recovery_reset` | | Terminó «Empezar de nuevo» y el runtime pasó a modo normal. |
| `recovery_restored` | | Terminó «Restaurar una copia» y el runtime pasó a modo normal con ella. |

## Ajustes de la máquina

`machine_settings {}` es una lectura exclusiva del editor de opciones de la
máquina (ADR 0005 y 0006): `{use_stream_deck, start_with_session}`, ambos booleanos.
Nunca viajan en las copias de configuración.
`set_machine_settings {use_stream_deck?, start_with_session?}` los cambia y
responde `ok` (no `applied`: no es una revisión de configuración) con la vista
resultante. Sin campos devuelve `invalid_request`; un valor igual al actual no
escribe nada. Primero guarda: si falla, responde `storage_error` con
`outcome: not_applied` y nada cambia. Después `use_stream_deck` toma o libera el
deck sin reiniciar el runtime; `start_with_session` solo se guarda, el editor lo
aplica. Automation recibe `permission_denied` en ambas operaciones.

Los avisos Board y Overview invalidan vistas independientes. El editor pide solo
la invalidada; Board e Inspector siguen requiriendo revisiones coincidentes para
presentarse juntos.

## Caras de visuales y edición atómica

`Appearance` y las vistas de apariencia incluyen `states`, mapa de hasta dos
identificadores a caras con texto, imagen y estilo propio. En `FieldEdit::Appearance`,
texto e imagen se reemplazan; `states` omitido conserva las caras del candidato
vigente, `{}` las elimina y un mapa explícito las reemplaza (`null` es inválido).
Las vistas siempre incluyen el mapa. Enviar solo la cara modificada elimina la
otra: el editor envía el mapa completo con `expected_revision`.
Cambiar plugin o tipo de visual, incluido pasar a Manual, elimina sus caras en la
misma edición; cambiar solo parámetros las conserva. Deshacer recupera ambas.
Los cambios de un lote se evalúan en orden: para configurar caras del nuevo visual,
enviar primero el cambio de visual y después el mapa explícito. Una apariencia sin
`states` nunca repone caras eliminadas por un cambio anterior del lote.

La apariencia base acepta `text_position`, `text_size`, `text_color` y
`text_band`. Cada campo omitido conserva lo guardado; `null` restablece su
predeterminado (posición automática, 13 px, `"#FFFFFF"`, barra activada).
Posiciones: `top`, `middle`, `bottom`, `above_image`, `below_image` y `hidden`.
El tamaño es entero 8–24, el color tiene forma `"#RRGGBB"` y la barra es booleana.
Las caras de `states` aceptan los mismos campos de estilo, pero un campo ausente
usa el predeterminado: el mapa se reemplaza, no se parchea por cara.

`AppearanceView` y cada `StateFaceView` incluyen los valores efectivos del estilo
y `text_position_automatic: bool`. La posición efectiva no fija la elección:
`hidden` con automático permite que escribir texto lo coloque abajo; `hidden`
elegido conserva y oculta todo el texto hasta cambiar la posición. Las vistas del
visual dinámico incluyen `text_size`, `text_color` y `text_band` junto con su
posición y texto resueltos; el `color` RGBA del plugin sigue siendo el fondo.
`source_text` conserva el texto original del plugin, ya acotado por su contrato,
para que un borrador pueda previsualizar el cambio de `hidden` a una posición
visible antes de guardar. No incluye el nombre ni el texto propio y no se usa
como respaldo de las caras de estado.

`plugin_visual` incluye `state` opcional con el identificador observado (el segundo
del manifest si no está disponible). Su texto está ya resuelto: sin texto propio,
vacío. `image` puede ser verdadero incluso en `unavailable`, porque existe el icono
de reposo. `plugin_visual_read` entrega ese icono con la misma revisión; los medios
propios siguen leyéndose con `media_read`.

`edit.changes` añade dos variantes:

- `{kind:"add_action", button_id, type_key, parameters}`: usa la misma validación
  que `add_action`; permite añadir un `set` de `visual` en la misma transacción.
- `{kind:"remove_action", id}`: solo admite un ID de acción; puede agruparse con
  volver el visual a `manual`.

Los IDs se resuelven al turno de Authority, con permisos vigentes y publicación
atómica: un fallo no publica una mitad y un deshacer revierte el conjunto. No se
repiten cambios tras `unknown`. El editor copia los campos del visual declarado
por la acción y no reemplaza un visual externo ajeno.

`edit.expected_revision` es opcional y decimal en cadena. Es el `view_revision`
del mismo origen y sesión obtenido al leer Inspector, no la revisión durable de
SQLite. Authority lo compara al turno del lote, antes de preparar candidatos o
asignar IDs. Si cambió devuelve `cursor_expired`/`not_applied` sin persistir. Puede
rechazar conservadoramente por un cambio visible aunque no cambie el documento.
Ausente conserva la semántica anterior y los clientes lo omiten al serializar.
No se aplica a otras operaciones ni autoriza reintentar una mutación incierta.

El worker del editor compara tipo y parámetros completos del visual derivado de
la acción original; `operation` no se copia si el visual no declara ese campo.
Todas las lecturas del botón y acciones restantes deben tener la misma revisión,
y el único Edit lleva esa precondición. Una acción nueva no roba un visual; una
acción editada o retirada solo cambia su vínculo exacto si ninguna restante lo
comparte. Ante revisión cambiada se conserva el formulario y Aplicar vuelve a
leer; no hay reintento automático ni dueño persistido.

`media_read {id, offset, media_ref?}` conserva el comportamiento anterior cuando se
omite `media_ref`. Una referencia explícita debe pertenecer a la apariencia del
botón consultable (imagen general o cualquiera de sus caras). Se revalida esa
pertenencia al completar cada lectura; no permite leer otros medios por digest.

Para guardar dos imágenes nuevas juntas, una conexión puede preparar una segunda
importación solo cuando la primera ya es una imagen preparada y no retenida. La
cuota global sigue en dos transferencias; no se amplía para copias, subidas en
curso o transferencias retenidas. El runtime captura ambas como un solo grupo
antes de encolar la publicación y conserva sus leases ante desconexión e
incertidumbre; se resuelven juntos sin replay.

Excepción acotada: un rechazo tipado `ViewChanged` antes de iniciar persistencia
devuelve el grupo de imágenes a preparado en la misma conexión, sin renovar el
vencimiento original de 60 s ni ampliar la cuota de dos. Así, guardar explícitamente
otra vez tras releer puede usar los mismos medios. Un fallo de escritura los libera
como antes; la incertidumbre mantiene el grupo retenido y no permite replay.
El editor cancela con `transfer_drop` los tokens conocidos de importaciones al
abandonar la tecla o cambiar de tipo/plugin; una importación tardía también se
descarta. Conserva cada token hasta confirmar la cancelación o su inexistencia;
solo esa limpieza admite reintentos acotados ante ocupación, sin impedir lecturas
ni repetir la edición. Si no puede completarla, cierra únicamente su conexión IPC
cuando no hay otra petición pendiente y reconecta: descarta las imágenes aún no
publicadas de esa conexión, conserva el texto y pide elegirlas otra vez. Cancelar,
desconectar o vencer libera las imágenes preparadas.

Framing sigue en v1. Las variantes nuevas requieren actualizar lectores cerrados;
editor y runtime se distribuyen juntos. Compatibilidad documental y decisiones:
[ADR 0021](adr/0021-estados-de-visuales-y-documento-v6.md) y
[ADR 0022](adr/0022-estilo-del-texto-y-documento-v7.md).

## Teclas de navegación y movimiento entre carpetas

En `board`, cada elemento ocupado de `keys` incluye `navigation` solo si la tecla
es de navegación: `{kind:"enter_folder", folder_id}` en la entrada de una carpeta
y `{kind:"return", folder_id}` en el retorno, con el ID de la carpeta a la que
llevan. Su ausencia indica una tecla ordinaria.

`edit.changes` admite `{kind:"move_into", id, folder_id}`. Mueve el botón `id`
al primer hueco libre de la carpeta `folder_id`. Authority elige el hueco al turno
de la edición, así que un cambio simultáneo no puede provocar un intercambio.
Una entrada se mueve con su subárbol y todas las identidades se conservan. Si el
botón ya está en esa carpeta, responde `applied` sin crear una revisión.

| Rechazo (`not_applied`) | Código |
|---|---|
| Carpeta sin huecos | `resource_exhausted`, con `details.cause` igual a `folder_full` |
| Retorno, o petición de Automation | `operation_not_allowed` |
| Carpeta dentro de sí misma o de una descendiente | `invalid_configuration` |
| Botón o carpeta inexistentes | `not_found` |
| ID de otra clase | `invalid_request` |

Automation tampoco puede cambiar un botón de carpeta con `move`, que solo actúa
dentro de la carpeta del botón, ni con `move_folder`. Por eso `rad-cli` no ofrece
esta operación. Un cambio aplicado se deshace con un solo `undo`.

`native_icon` añade `folder` y `return` para las teclas de navegación sin imagen ni
visual externo, tanto en las apariencias compuestas como en `get_section`. Con
posición automática, su `text_position` pasa de `middle` a `below_image`, o a
`hidden` si el retorno conserva su nombre original y no tiene texto, según
[ADR 0030](adr/0030-teclas-de-navegacion-reconocibles.md).

Estas adiciones conservan el framing y JSON CLI en v1. Un cliente con DTO cerrado
necesita actualizarse para leer `navigation` y los valores nuevos de `native_icon`.
Un runtime anterior rechaza `move_into` con `invalid_request`; editor y runtime se
distribuyen juntos. El documento guardado no cambia.

## Teclas no disponibles o parciales

`usability` indica qué haría una pulsación en este momento, según la
[regla del dominio](domain.md#tecla-no-disponible-o-parcial):

| Valor | Significado |
|---|---|
| `usable` | Funciona. Es el valor de un campo ausente y nunca se envía. |
| `partial` | Una parte del plan se ejecutaría, o falta el dato que muestra la tecla. |
| `unusable` | Tocarla no haría nada. |

Aparece en cada elemento ocupado de `keys` en `board`, para cualquier carpeta, y en el
visual de esa tecla. `plugin_visual` lo entrega solo al editor: para automatización
podría revelar algo sobre acciones restringidas, y ahí su ausencia no indica nada.
Si cambia por la fuente, aumenta la `revision` del visual, sin tocar `view_revision`.
Si cambia por los plugins instalados, aumenta `view_revision`. En ambos casos se emite
un aviso Board. Es solo presentación: el cliente puede pedir `run` con cualquier valor.

No equivale a `availability`, que conserva su significado y describe la observación
actual del visual. Puede valer `unavailable` con una tecla `usable`: mientras se
asienta una suscripción nueva o si no se pudo decodificar la imagen del plugin.

`broken_image` vale `true` en un visual cuando el plugin envió una imagen que no se
pudo decodificar; en otro caso se omite. Una imagen propia que no carga se detecta al
leerla con `media_read`.

La adición conserva el framing y el JSON de la CLI en v1. Un cliente con DTO cerrado
necesita actualizarse para leer `usability` y `broken_image`. Con un runtime anterior
los campos faltan y la tecla se interpreta como `usable`, sin imagen rota; editor y
runtime se distribuyen juntos.

## Duplicar una tecla

`duplicate` recibe `id` (botón fuente), `folder_id`, `position` y el booleano
opcional `replace`, cuyo valor omitido es `false`. Sin reemplazo, un destino
ocupado se rechaza con `busy`. Con `replace: true`, se captura primero la
tecla fuente y se reemplaza el ocupante; si este abre una carpeta, se elimina
todo su contenido. El retorno está protegido. La copia crea identidades nuevas
y publica una sola revisión, reversible con un solo `undo`. Solo el editor
puede pedir esta operación. Una fuente de carpeta copia todo el subárbol,
incluso al pegar dentro de sí misma o sobre una descendiente. Superar el límite
de identidades vigentes rechaza la operación con `resource_exhausted`, sin
publicación parcial.
