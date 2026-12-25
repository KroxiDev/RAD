# Experiencia de usuario

Esta norma define el aspecto, el comportamiento y los textos del editor.
El estilo visual debe ser simple, oscuro y profesional, cercano a Elgato sin
clonar su identidad. La [arquitectura](architecture.md) define las responsabilidades
del editor y el [roadmap](roadmap.md#ux-pendiente) recoge los cambios pendientes.

## Principio

El usuario ve el funcionamiento, no el mecanismo. RAD se usa sin conocimientos
técnicos; los detalles técnicos existen y están a mano para quien los busque, fuera
del uso normal. Vale para todo el programa. La CLI es la vía técnica y conserva el
detalle.

- **S1 · Funcionamiento, no mecanismo.** En el uso normal no aparecen IDs,
  revisiones, generaciones, códigos, rutas, bytes ni nombres de procesos.
- **S2 · Detalles técnicos.** En Ajustes, «Automatización» reúne los permisos
  y los identificadores para scripts. «Ver registro» abre el registro de RAD en
  Aplicación y el de cada plugin compatible en su ficha. La versión actual se
  muestra directamente en Actualizaciones.
  «Ver detalles» se reserva para errores con diagnóstico. «Copiar diagnóstico»
  copia el detalle mostrado solo al pulsarlo, sin incluir contraseñas, datos
  de formularios ni registros. En fallos del servicio, del inicio automático
  o de una actualización, el detalle combina un código de error con la unidad
  del servicio o la versión de RAD. Excluye rutas y salidas de comandos.
  Los formularios sin fallos y las operaciones satisfactorias, incluidas
  «Probar» y las actualizaciones, omiten estos controles.
- **S3 · Mensajes llanos con una acción.** Cada error dice qué pasó y ofrece qué
  hacer; siempre hay una salida.
- **S4 · El sistema decide lo que puede decidir solo.** Conserva los IDs al restaurar
  cuando es seguro, resuelve un resultado incierto volviendo a leer el estado, usa el
  idioma del sistema y aplica valores por defecto sensatos. Al usuario solo se le
  pregunta lo que cambia su resultado.
- **S5 · Cada control aparece solo cuando se puede usar.**

## Textos e idiomas

- Cada texto visible se pide por clave a un catálogo por idioma, embebido; hoy,
  inglés y español, con el inglés como respaldo. Añadir un idioma es añadir un
  catálogo.
- Los textos de un plugin (acciones, visuales, campos y opciones) vienen de su
  manifest con sus traducciones; sin traducción se muestra el texto del plugin
  ([ADR 0020](adr/0020-textos-de-plugins-y-plazo-fijo.md)). El editor nunca
  traduce a un plugin con claves propias.
- El idioma por defecto es el del sistema; se cambia en las preferencias del editor.
- La API entrega códigos y el editor los traduce por catálogo. Un código desconocido
  se muestra como «Algo salió mal» con «Ver detalles».

## Vocabulario

Referencia en español; el catálogo inglés usa sus equivalentes.

- **Copia:** usar este término del [glosario](../CONTEXT.md) para exportar y
  restaurar; el contenido portable y sus exclusiones están en [formatos](formats.md#copias-radpkg).
- **Tecla:** en la interfaz nombra tanto la tecla física como el botón que la
  ocupa; el usuario no necesita distinguirlos. El código y la documentación
  técnica usan los términos del glosario.
- **Contraseña:** nombre visible de una credencial.
- **Acciones:** Reintentar · Instalar · Actualizar · Escribir la contraseña ·
  Restaurar una copia · Empezar de nuevo · Deshacer · Ver detalles.
- **Estados de un plugin,** solo cuatro: listo · necesita la contraseña · necesita
  actualización · no funciona, con [Reintentar] [Ver detalles]. Selección,
  generación, residuales e incertidumbre van a «Ver detalles».

| Situación | Mensaje | Acciones |
|---|---|---|
| Antes de restaurar | «Se reemplazará tu configuración actual por la de esta copia» | Confirmar |
| Restauración hecha | «Configuración restaurada» | Deshacer |
| La copia usa plugins que faltan | Nombra los plugins | Instalar |
| Falta una contraseña | «Necesita la contraseña» | Escribir la contraseña |
| Límite de elementos | «No se pueden crear más botones: se alcanzó el máximo» | — |
| Configuración ilegible | «No se pudo abrir tu configuración» | Restaurar una copia · Empezar de nuevo · Ver detalles |
| Configuración de una versión más nueva | «Actualiza RAD para abrir esta configuración» | Ver detalles |
| Carpeta de datos insegura | «RAD no puede usar su carpeta de datos» | Ver detalles |
| El runtime no arranca | «RAD no pudo arrancar» | Reintentar · Ver detalles |
| Tope de reinicios alcanzado | «RAD se detuvo por un error» | Reintentar · Ver detalles |
| Instalar un plugin | Qué se instala y de dónde, con «Instala solo plugins de fuentes en las que confíes» | Instalar |
| Actualización desde otro origen | Ambos orígenes, en lenguaje llano | Confirmar |

## Distribución del editor

El editor usa una paleta propia de grafito con acentos ámbar. Cambiar el tema
del escritorio deja intactos los colores de RAD. La cabecera mantiene visibles
el estado del dispositivo y el acceso a Ajustes o la vuelta a las teclas.

- **Confirmaciones.** En el tablero y en Ajustes, los mensajes breves como
  «Guardado» y «Tecla copiada» se ven durante nueve segundos y se desvanecen
  durante el décimo, incluso sin interacción. Cada confirmación reinicia el
  plazo. Los errores, los avisos que requieren una acción, las operaciones en
  curso y la opción «Copiar ruta» siguen visibles hasta que otro mensaje los
  reemplace o se resuelva la situación.
- **Teclas.** La rejilla se centra en el espacio a la izquierda del panel de
  Acciones. El nombre de la carpeta y los controles de historial quedan junto
  al tablero. En una subcarpeta, Esc regresa a la carpeta superior una vez
  cerrada la edición o cancelada la elección de acción. Si falta espacio,
  todas las filas siguen al alcance mediante desplazamiento.
- **Panel derecho.** Siempre ocupa el mismo ancho para una ventana dada, hasta
  420 px. Al seleccionar una posición, incluso vacía, su editor ocupa el lugar
  de Acciones. La rejilla conserva el tamaño y la posición para que se pueda
  pasar de una tecla a otra sin perder la referencia. Cerrar la edición devuelve
  la paleta. «Añadir» permite elegir una acción para la tecla actual y volver.
- **Edición.** El título de la tecla permite editar su nombre. El número de
  tecla sigue visible y el nombre se guarda o descarta junto con el resto
  del borrador. El nombre pendiente se conserva al cambiar el visual, incluso
  al añadir o quitar una acción vinculada. Si también se editaron la apariencia,
  las opciones del indicador o las acciones, se guardan o descartan esos cambios
  antes de elegir otro visual. Las caras y las imágenes se toman de la nueva
  lectura de la tecla.
  El texto que aparece en la tecla se edita junto a la vista previa.
  En una ventana de escritorio, la vista previa, el texto, la
  imagen, el gesto y una secuencia habitual de hasta tres acciones deben caber
  sin desplazar el panel. Para planes largos o ventanas pequeñas, se desplaza
  el contenido y las acciones del pie siguen al alcance.
- **Ajustes.** El menú lateral separa Stream Deck, Aplicación, Plugins, Copias,
  Automatización y Actualizaciones. El contenido muestra una sección
  por vez. En ventanas estrechas, un selector ofrece las mismas secciones.
- **Transiciones.** Al entrar en la edición se desliza solo el contenido del
  panel, de derecha a izquierda. Al entrar en Ajustes se desliza la pantalla
  en el mismo sentido. El regreso invierte el movimiento en ambos casos.
  La transición se omite al cambiar de tecla o sección y al recibir datos nuevos.

## Comportamientos

- **Resolver antes de preguntar.** Ante un resultado desconocido, el editor vuelve a
  leer el estado y muestra lo que ocurrió; solo si no puede saberlo lo dice en
  lenguaje llano. La acción se repite solo si el usuario la pide.
- **Automatización.** En Ajustes, «Consultar», «Modificar» y «Ejecutar»
  definen los permisos globales. «Excepciones e identificadores» permite
  recorrer carpetas sin cambiar la carpeta activa del deck. Parte de la
  tecla seleccionada, si la hay. Las posiciones distinguen a las teclas con
  el mismo nombre. Se pueden copiar los identificadores de la carpeta, la
  tecla y cada acción del plan.
  La tecla hereda los permisos globales y cada acción hereda los de la
  tecla. Al desactivar la herencia, los permisos propios empiezan con los valores
  efectivos publicados. Cada «Aplicar permisos» guarda solo el cambio de su
  fila. Los permisos globales se aplican por separado. Tras enviarlos,
  el editor espera a leer los permisos publicados antes de admitir otro
  cambio. Si falla esa lectura, «Volver a leer los permisos» recupera los
  permisos globales y después el tablero si falta para las excepciones.
  Si las revisiones difieren, el editor vuelve a leer ambas vistas una vez.
  «Reintentar» permite recuperar las excepciones sin repetir el envío ni
  perder los borradores. Modificar o ejecutar activa la consulta y
  desactivar la consulta quita también los otros dos permisos.
- **Copias.** En Ajustes → Copias, «Export Backup» («Exportar copia» en español)
  guarda con un clic la configuración publicada en `~/RAD Backups`, fuera de los
  datos de RAD, con un nombre nuevo sin sobrescribir otras copias. No exporta al
  abrir la sección. Ambas opciones de exportación piden guardar los borradores
  antes de iniciar. Al terminar, el editor deja la copia seleccionada para la
  restauración manual y muestra solo el nombre del archivo. «Copiar ruta» en el
  aviso de éxito copia la ruta del archivo guardado aunque se escriba otro destino.
  La copia excluye las contraseñas y los ejecutables de plugins.
- **Restaurar.** Se confirma en Copias y se puede deshacer. Al pasar a otra
  sección de Ajustes con una restauración pendiente, se ofrece volver a
  revisarla o cancelarla.
- **Plugins.** Los oficiales se instalan desde una lista, con un botón. Para
  instalar uno de terceros se pega su enlace de GitHub. Actualizar usa el origen
  registrado. «Información del plugin» muestra el origen y permite consultar los
  recursos declarados. «Mantenimiento» agrupa «Reinstalar» y «Volver a anterior»
  cuando están disponibles. Mientras un plugin funcione, no se muestran mensajes.
- **Registros.** Solo al pulsar «Ver registro» se solicitan los mensajes recientes.
  El botón se mantiene visible mientras RAD actualiza otras vistas. Si se pulsa
  durante una actualización, RAD consulta el registro en cuanto termina. Las
  pulsaciones repetidas mientras la consulta está pendiente cuentan como una.
  El editor indica si no hay mensajes y cuántos descartó RAD, si corresponde.
  Al salir de la sección, cerrar la ficha o perder la conexión, el editor oculta
  el registro e ignora las respuestas pendientes. Una operación que cambia la
  selección de un plugin o un aviso de plugins invalida solo el registro del
  plugin. Los paquetes incompatibles conservan su diagnóstico sin ofrecer
  «Ver registro».
- **Paleta de acciones.** «RAD» reúne Carpeta, Esperar, Suspender, Brillo y
  Abrir aplicación. «Aplicaciones» conserva los accesos directos y empieza
  colapsado. Cada plugin agrupa sus acciones. «Indicadores» reúne los visuales
  independientes de todos los plugins. La búsqueda filtra por el nombre del
  indicador, el plugin o la categoría. Se puede arrastrar una acción o indicador
  o elegirlo y pulsar la tecla de destino. Esc cancela la elección. Desde
  «Añadir», el destino es la tecla abierta. Al elegir Esperar
  o Brillo por clic, se puede ajustar el valor antes de añadir la acción.
  Cancelar deja libre una posición que estaba vacía.
- **Abrir aplicación.** El buscador del inspector permite elegir la aplicación.
  La acción se guarda al elegir, sin selección predeterminada. En una posición
  vacía, la tecla se crea en ese momento. Conserva el nombre escrito por el
  usuario o toma el de la aplicación y usa su icono cuando está disponible.
  Si la posición deja de estar disponible antes de elegir la aplicación, el
  buscador se cierra. El nombre escrito se puede recuperar en otra posición vacía.
  En un lanzador existente se elige otra aplicación desde la acción y se
  confirma el cambio de la tecla con «Guardar».
- **Iconos de Aplicaciones.** Solo la lista de la paleta muestra el icono propio
  de cada aplicación. Las filas comparten un recuadro de 29×29 px y radio de
  7 px, que baja a 26×26 px en la vista compacta. El icono cabe centrado en
  18×18 px sin deformarse. Solo se busca para filas visibles con la categoría
  abierta o una búsqueda activa. El recuadro permanece vacío hasta que llega
  el icono o el glifo genérico definitivo, con un fundido de hasta 0,2 s. La
  carga tiene su propio worker y los resultados, incluso los ausentes, caducan
  tras 30 s sin mostrarse.
- **Menú Imagen.** Sus opciones (Biblioteca de iconos, Usar icono de la app,
  Importar y Quitar imagen) se ven como botones desde el primer momento, no como
  texto que solo se distingue al pasar el puntero; Quitar imagen usa el estilo
  de acción destructiva. Importar o quitar una imagen se aplica al guardar la tecla.
  Si falta el icono de la aplicación, la tecla conserva su apariencia. El editor avisa
  cuando el usuario pidió el icono y omite el aviso en la búsqueda automática.
- **Biblioteca de iconos.** En Imagen → Biblioteca de iconos (apariencia manual),
  200 iconos Phosphor regulares se buscan por nombres y etiquetas en español o
  inglés y se recorren por grupos. La biblioteca ocupa el mismo panel derecho
  que la edición de la tecla. Al cerrarla se vuelve a esa edición.
  Elegir un icono habilita colores sólidos de icono y fondo, con
  muestras y selector personalizado, y una barra de tamaño del 50% al 100%, de 5
  en 5 y al 100% por defecto; abrir la biblioteca por sí solo no cambia la tecla. «Guardar»
  es la única acción primaria y publica también el resto del borrador; «Cancelar»
  o Esc descarta solo la elección del icono, sin borrar los otros campos editados.
  Cambiar de tecla, entrar a Ajustes o a un formulario, o perder la conexión
  invalida la elección local aún no enviada. Importar
  PNG/JPEG propio sigue disponible. Los SVG son exclusivamente los incluidos:
  no se aceptan SVG externos. Se guarda un PNG, incluido en las copias, no una
  receta editable. Este equipo recuerda qué icono, colores y tamaño produjeron
  cada imagen guardada desde la biblioteca: al reabrirla sobre esa imagen parte de
  ellos, con el icono seleccionado y a la vista, y «Guardar» se habilita solo ante
  un cambio. El recuerdo no viaja en las copias ni a otro equipo; si falta o no se
  puede leer, la biblioteca abre sin selección, como antes.
- **Suspender.** Acción nativa con media luna en el grupo RAD. Activa
  inmediatamente el mismo reposo configurado por inactividad, incluso
  cuando el reposo automático está desactivado. Cualquier tecla despierta sin
  ejecutar su acción; conserva carpeta y brillo. La luna predeterminada no
  reemplaza una imagen propia ni un visual de plugin.
- **Brillo.** El ajuste admite de 10% a 100%. La acción nativa «Brightness»
  («Brillo» en español), en el grupo RAD, solo permite elegir subir o bajar:
  cada ejecución cambia el brillo vigente en diez puntos porcentuales, con
  saturación en 10% y 100%. El valor se guarda y se refleja en Ajustes; no hay
  cantidad ni paso configurables, y alcanzar un límite no genera otra escritura.
- **Respuesta de la tecla física.** Mientras se presiona una tecla del Stream Deck,
  su cara se ve algo más pequeña y oscura. Al soltar vuelve a su aspecto normal,
  y un toque breve se muestra durante al menos 0,12 s. Las posiciones vacías no
  cambian. Las teclas de carpeta y de volver responden con la navegación y la
  presión que despierta el deck solo lo despierta. Si la tecla deja de ocupar
  esa posición mientras se presiona, el efecto no pasa a la que la reemplaza.
- **Aviso de fallo en la tecla física.** Si falla o vence una acción iniciada desde
  el deck, o RAD no puede admitirla, la tecla muestra un borde rojo durante 2 s.
  Otra pulsación de la misma tecla lo quita antes. El éxito no muestra nada.
  Tampoco avisan «Probar», la automatización, pulsar una tecla cuya acción sigue
  en curso ni soltar un «mantener» antes de que termine el plan. El aviso
  acompaña a la tecla si se mueve y no aparece sobre otra al cambiar de carpeta.
  En reposo no se muestra ni despierta el deck. «Abrir aplicación» solo detecta
  un fallo al lanzarla. Una tecla no disponible muestra su símbolo en vez del borde.
- **Teclas no disponibles.** Una tecla se apaga solo si tocarla ahora no haría nada:
  falta el plugin de una de sus acciones, o la fuente que muestra no responde y el
  plan no puede empezar. Toda la cara, con su texto, queda en gris y con poca luz,
  sin marcas. El aspecto nunca impide la acción, que se intenta igual.
  Al tocarla en el Stream Deck aparece enseguida un enchufe tachado sobre un disco
  rojo, con el texto de la tecla legible debajo. Dura 3 s desde que se suelta y se
  funde en 0,25 s. Otra pulsación reinicia la cuenta. Desaparece al instante si la
  tecla vuelve a servir, y también en reposo o al desconectar el deck.
  En el editor, un clic solo selecciona la tecla. «Probar», con el botón o con doble
  clic, muestra el mismo símbolo en la rejilla y no en el Stream Deck. Tocar el
  Stream Deck tampoco lo muestra en el editor.
  Al entrar en una carpeta, cada tecla aparece encendida o apagada como estaba la
  última vez hasta que la fuente responde, o durante 1 s como máximo.
  Una acción con apariencia manual no observa su fuente: con OBS cerrado, la tecla
  sigue encendida y falla con el borde rojo.
- **Teclas que funcionan en parte.** Si la fuente no responde, pero algún paso se
  ejecutaría, la tecla sigue encendida con un triángulo ámbar en la esquina. Ocurre
  con «abrir OBS, esperar, cambiar de escena» mientras OBS está cerrado.
- **Imagen rota.** Si no se puede cargar la imagen propia, o el plugin envía una que
  no se puede leer, la tecla sigue encendida.
  Muestra una imagen tachada en gris, el triángulo ámbar y debajo su texto o, si
  falta, su nombre, aunque se haya elegido «Sin texto». Si el plugin aporta un icono,
  se conserva el icono y solo se añade el triángulo.
- **Una sola marca por tecla.** Una tecla apagada no lleva ninguna. El triángulo
  prevalece sobre la marca ámbar de dos barras, que indica que el último dato puede
  estar desactualizado. En la rejilla del editor, solo esta última lleva una etiqueta
  de texto. La vista previa del panel no se apaga, para poder editar la cara, y
  conserva las etiquetas de ambos estados.
- **Opciones de los plugins.** Cada opción se muestra con su nombre, nunca con
  su valor interno. Una opción obligatoria empieza en la primera, que el plugin
  pone como recomendada; en OBS y Audio es «Alternar». Una opción fija opcional
  se elige directamente en el menú, sin casilla «Fijar». Si falta el valor,
  el menú muestra la primera opción. El plugin debe usarla como predeterminada
  para que la selección visible coincida con su comportamiento.
- **Detalle de las acciones de plugins.** En la lista de acciones de la tecla, la
  segunda línea dice qué hace cada una: «Alternar» o «Micrófono USB · Alternar».
  Reúne las opciones elegidas en el orden del formulario, separadas por « · », y se
  recorta si no cabe, sin cambiar el tamaño de la fila. Una opción fija opcional sin
  valor muestra la primera, igual que el formulario. Se omite todo dato sin nombre
  legible: nunca aparece el valor interno, tampoco si el plugin lo repite como
  etiqueta por no conocer otro nombre. Tampoco aparecen textos libres, números ni
  casillas: fuera del formulario les falta contexto, y un texto podría ser privado.
  La fila aparece al instante. Los nombres que da el plugin, como una escena o un
  dispositivo, llegan después en segundo plano, sin aviso de carga ni de error, y se
  conserva el último conocido durante la sesión. Se piden al abrir la tecla, al
  cambiar lo guardado o al quedar listo el plugin, como máximo una vez cada 30
  segundos por lista, o cada 5 si no llegó ningún nombre.
- **Gestos.** El editor ofrece pulsar, mantener o pulsación larga solo si la acción
  los admite.
- **Pantallas.** Ajustes y los formularios ocupan la ventana o el panel de la tecla,
  sin ventanas flotantes; «Volver» y Esc regresan. Con cambios sin aplicar, la
  pantalla se queda y ofrece «Descartar».
- **Cambios sin recarga visible.** Lo que cambia se reemplaza de una vez, sin
  «Cargando…» ni huecos intermedios: el panel de la tecla, sus imágenes y las caras
  de plugins siguen visibles hasta que llega su versión nueva. Al cambiar de
  carpeta, la nueva se muestra al instante. El editor y el runtime conservan las
  imágenes de las carpetas visitadas y precargan las de la carpeta superior y las
  subcarpetas, con un tope de 8 MB cada uno fuera de la carpeta visible. Una imagen
  que aún no llegó aparece en el editor con un fundido de 0,15 s, junto con las
  demás; en el Stream Deck, todas a la vez y nunca como imagen rota mientras
  cargan. Al seleccionar una tecla, el panel dice «Cargando…» solo si
  tarda más de 0,4 s.
  Una actualización de otra parte de la configuración conserva el borrador de la
  tecla seleccionada y actualiza sus campos intactos contra la nueva lectura.
  Si se sigue editando la tecla mientras se guarda, el editor conserva los
  cambios posteriores aunque se vuelva al valor anterior. «Descartar» recupera
  el último guardado confirmado. Si se pulsa «Descartar» mientras se desconoce
  el resultado de un guardado, el editor debe volver a leer la tecla antes de
  permitir otro guardado. Si se conserva el borrador y falla la actualización
  del tablero, se puede volver a pulsar «Guardar» mientras la tecla siga
  editable. El editor nunca reenvía un guardado automáticamente.
  Los campos editados localmente se conservan aunque también cambien fuera del
  editor. Los parámetros de cada acción se comparan por separado. Si falla la
  lectura de la tecla, su nombre sigue visible y salir con cambios pendientes
  requiere confirmación. «Reintentar» recupera la lectura para seguir editando.
  Al confirmar el runtime una operación de deshacer, rehacer o restaurar una
  copia, el editor descarta el borrador que había al pedirla. Conserva las
  ediciones posteriores de la misma tecla. Si al guardar cambió la revisión,
  vuelve a leer la tecla y deja esos cambios pendientes de guardar.
- **Borrar.** La papelera del panel o Supr borran la tecla seleccionada, o la
  carpeta a la que entra, sin confirmación. Supr solo actúa en la vista
  principal de la tecla, con las mismas restricciones que copiar y pegar.
  Ctrl+Z la recupera. Ctrl+Mayús+Z o
  Ctrl+Y rehacen el cambio. Con el foco en un campo de texto, deshacer y rehacer
  actúan sobre ese campo.
- **Copiar y pegar teclas.** Ctrl+C copia la tecla seleccionada y Ctrl+V la pega
  en la posición seleccionada de la carpeta visible. Se copia su contenido publicado
  al pegar; las carpetas incluyen su subárbol. Pegar sobre una tecla la reemplaza
  (una carpeta, con su contenido) y selecciona la nueva tecla en la misma
  actualización; Ctrl+Z deshace cada pegado en un paso. Cambiar de carpeta mientras
  llega la respuesta cancela esa selección pendiente. Copiar muestra «Tecla copiada»;
  pegar con éxito no agrega un aviso. Si la fuente ya no existe, se avisa «La tecla
  copiada ya no existe». Volver y pegar sobre la propia fuente no producen cambios.
  Los atajos solo actúan en Teclas, sin formulario ni menú abierto y sin foco en
  texto; dentro de un campo se conserva el copiar y pegar de texto. Copiar otro
  contenido al portapapeles invalida el pegado de tecla; no hay atajo para cortar.
- **Mover una tecla.** Al arrastrarla, su cara (imagen, texto o cara de plugin,
  tal como se ve en el deck) sigue al puntero al tamaño de la tecla, tomada por el
  mismo punto; la original queda atenuada hasta soltar. Las acciones y la carpeta
  de la paleta se arrastran con su nombre. Si la tecla seleccionada cambia de
  posición en el tablero, sigue seleccionada. Si desaparece, queda seleccionada
  la posición, que puede recibir otra tecla. Soltarla sobre una tecla normal
  intercambia ambas y soltarla en un hueco la deja ahí.
- **Mover una tecla a otra carpeta.** Al arrastrar una tecla sobre una carpeta,
  esta se resalta con «Mover a» y su nombre. Sobre la tecla de volver, el resalte
  dice «Mover a la carpeta superior». La tecla arrastrada se vuelve más
  transparente para que se vea el destino. Al soltar, entra en el primer hueco
  libre y el tablero no cambia de carpeta. Conserva sus acciones, permisos
  y apariencia. Una carpeta arrastrada entra con todo su contenido.
  La tecla de volver no sale de su carpeta: soltarla sobre otra tecla,
  aunque sea una carpeta, las intercambia. Si no quedan huecos, el editor avisa
  «No hay posiciones libres en esta carpeta» y nada cambia. Ctrl+Z deshace
  cada movimiento en un paso.
  Si la tecla arrastrada está seleccionada y tiene cambios sin guardar, no se
  mueve: el editor ofrece «Seguir editando» o «Descartar», como al salir de ella.
  Desde el envío hasta la siguiente lectura del tablero, su inspector queda en
  modo de solo lectura.
- **Carpetas y tecla de volver.** Sin imagen propia, una carpeta muestra un icono
  de carpeta con su nombre debajo y la tecla de volver muestra una flecha.
  La imagen, el texto, el estilo y los indicadores elegidos por el usuario tienen
  prioridad. RAD crea la tecla de volver con el nombre «Return», que no se muestra.
  Si se cambia ese nombre, se escribe un texto o se elige una posición visible en
  «Estilo del texto», aparece junto a la flecha, debajo de ella por defecto.
  Una posición elegida se respeta aunque el texto quede sobre el icono.
  El editor, la vista previa y el Stream Deck siguen la misma regla.
- **Mover una carpeta.** Sin cambios pendientes, el editor de su tecla de
  entrada ofrece «Mover carpeta». Se elige la carpeta de destino por nombre
  y una posición libre en su rejilla. La posición de la entrada distingue
  nombres iguales. Recorrer las carpetas mantiene la navegación del deck y
  excluye la carpeta que se mueve y sus descendientes. «Volver» permanece
  en su carpeta. Al cambiar de destino se vuelve a elegir la posición.
  Si fallan las lecturas del tablero y de la carpeta de destino, basta
  pulsar «Reintentar» una vez para volver a solicitar ambas lecturas.
  «Mover» comprueba de nuevo la carpeta, la revisión y el hueco antes de
  enviar la petición. Si la vista cambió se vuelve a elegir el destino.
  Esta comprobación y `MoveFolder` son dos peticiones. Si otra edición ocupa
  el hueco entre ambas, el runtime puede intercambiar las teclas y conserva
  las dos. Ctrl+Z permite deshacer el movimiento.
  Desde el envío hasta la siguiente lectura del tablero, el inspector de
  la tecla de entrada queda en modo de solo lectura. Se puede seleccionar
  otra tecla. Si falla la lectura, «Reintentar» consulta el tablero sin
  repetir el movimiento.
- **Progreso.** Las transferencias muestran una barra.
- **Puesta en marcha.** El editor arranca RAD y ofrece «Iniciar RAD con el equipo»;
  el usuario nunca usa la terminal ([ADR 0012](adr/0012-servicio-gestionado-por-el-editor.md)).
  Cambiar el autoinicio queda pendiente hasta confirmar la unidad y el ajuste del
  runtime. Si falla alguno de los pasos, se relee el ajuste y se reconcilia la unidad,
  sin repetir la modificación original. Si no se puede resolver, se ofrece
  «Reintentar» en lugar de mostrar interruptores con un estado no confirmado.
  Tras un reinicio por error, el editor avisa y deja el motivo y la hora en
  «Ver detalles». Al cerrar el aviso, esa sesión del editor solo vuelve a mostrarlo
  si el runtime comunica otra salida.

## Indicadores

Un indicador cambia la apariencia sin añadir un paso al plan. En una posición
vacía, si el esquema admite los valores iniciales sin campos obligatorios ni
contraseñas, se crea la tecla y se asigna el indicador sin pedir «Aplicar».
Si falta información, se abre el formulario del plugin antes de crear la tecla.
Cancelar en ese momento conserva la posición vacía.

El nombre escrito para la tecla se muestra sin editar mientras llega el
formulario o se crea la tecla y se actualiza el tablero. Si otra tecla ocupa
esa posición o cambia la carpeta, el editor conserva el nombre y los campos
pendientes sin seleccionar al nuevo ocupante. Elegir una posición vacía
recupera el borrador sin enviar nada. Si hay un formulario, se completan los
campos obligatorios y se pulsa «Aplicar». Si solo queda el nombre, se puede
editar y volver a elegir el indicador. También se puede volver atrás y
descartar el borrador, incluso sin conexión o sin posiciones libres.

La creación y la asignación son dos ediciones que se deshacen por separado.
El editor comprueba la carpeta, la posición y el contenido de la tecla recién
creada. También comprueba que la configuración siga en la revisión guardada al
crear la tecla. Así detecta incluso el intercambio de dos teclas idénticas sin
añadir pasos al historial. La asignación usa la misma revisión de la vista que
la comprobación. Si el editor no puede confirmar el destino, avisa y evita
repetir la operación o borrar contenido. La tecla puede quedar sin indicador.
Después de crear la tecla o perder una respuesta, el editor espera a leer el
tablero antes de aceptar otro destino para el borrador. Si falla la lectura,
Teclas muestra un único botón «Reintentar», incluso sin borrador. Sigue
disponible al cerrar el panel o elegir otra tecla. Recupera el tablero y,
si falta, la lectura de la tecla seleccionada. La creación y la asignación
del indicador no se repiten.
Al releer el tablero después de guardar, el editor selecciona la tecla creada
aunque se haya movido dentro de la misma carpeta. Si ya no está, conserva
el nombre escrito y deja la selección vacía aunque otra tecla se vea igual.
Si el usuario eligió otra tecla durante el guardado, se respeta su elección.

El panel de la tecla muestra la vista previa del indicador y permite elegir
otro o volver a Manual. Los visuales independientes de opciones fijas muestran
sus campos junto a la vista previa, con los textos del plugin. Métricas ofrece
Estilo («Texto» o «Barra de uso») y Nombre («Visible» u «Oculto»). En RAM y
VRAM, Valor ofrece «Actual y total», «Solo actual» y «Porcentaje». «Guardar»
publica los cambios y la vista previa se actualiza cuando el plugin entrega la
nueva lectura. Volver a elegir el mismo indicador conserva sus opciones.
Los visuales con opciones dinámicas o contraseñas conservan «Configurar…».

Si solo hay un indicador, «Añadir acción» abre la paleta de acciones. Cuando la
tecla también tiene acciones, conserva el plan y sus controles de edición.

## Teclas con dos estados observados

Al guardar una acción con visual vinculado, la tecla muestra su estado sin elegir
otro visual. Cambiar sus parámetros sincroniza el visual; retirarla vuelve a
Manual si era el visual vinculado. Un visual externo ajeno se conserva. Los
visuales vinculados quedan fuera de «Indicadores» y del selector de apariencia.
Las teclas antiguas ganan el vínculo al guardar su acción, sin migración
automática.

Cambiar el visual a otro plugin o tipo, o pasar a Manual, borra el texto y la
imagen propios de cada estado; Ctrl+Z los recupera. Cambiar solo el dispositivo,
la escena u otro parámetro los conserva.

Los visuales de dos estados, tanto independientes como vinculados, muestran dos
pestañas junto a la vista previa con los textos traducidos del manifest. En un
indicador independiente, las opciones fijas son comunes a ambas caras. Al abrir
el panel se selecciona el estado observado si está disponible. El texto, la
imagen importada, la biblioteca de iconos y el estilo editan la cara elegida.
Cada cara tiene un estilo independiente y una cara nueva empieza con el
predeterminado. Cambiar de pestaña conserva el borrador de texto, estilo y
medios de ambas caras; invalida la elección local aún no guardada de la biblioteca,
como cambiar su destino. Una respuesta tardía nunca se aplica a otra cara.

La primera observación que llega tarde selecciona la pestaña real solo mientras
no se haya elegido una pestaña ni editado su cara o abierto la biblioteca. Después
la selección del usuario no sigue alternando con la fuente. «Usar icono de la
aplicación» solo se ofrece en apariencia manual: ese atajo escribe la imagen base,
no una cara externa. Las caras conservan importación de imagen y biblioteca.

Cada estado trae un icono reemplazable. Sin texto propio, solo icono, también en
escenas. Una fuente no disponible muestra el segundo estado con el aspecto de una
[tecla no disponible o parcial](#comportamientos). Una observación vencida conserva la
marca ámbar. No se cuenta cuántas veces se pulsó.

## Estilo del texto

El botón «Text style» («Estilo del texto») junto al campo de texto abre en el
panel derecho los controles de la cara elegida. Se presentan en el orden de la tabla.

| Control | Opciones | Deshabilitado cuando |
|---|---|---|
| Posición | Top, Middle, Bottom, No text (Arriba, Centro, Abajo, Sin texto) | Nunca |
| Junto a la imagen | Over the image, Moves the image (Sobre la imagen, Mueve la imagen) | Centro o Sin texto |
| Tamaño | Barra de 8 a 24 px, paso 1 y número visible; predeterminado 13 | Sin texto |
| Color | Muestras y selector, con blanco como primera muestra y predeterminado | Sin texto |
| Barra | Bar behind the text (Barra detrás del texto), activada por defecto | Sin texto o texto que no va sobre una imagen |

La vista previa cambia al instante y «Guardar» aplica todo el borrador. El tamaño
y el color afectan también al nombre y al texto enviado por plugins. Apagar la
barra conserva el texto sin contorno ni sombra; activarla conserva el
oscurecimiento de fondo existente. El tamaño se escala respecto de una tecla de
96 px: la vista previa es proporcional sin mínimo y la rejilla usa un mínimo de
9 px para mantenerla legible.

El automático es el estado inicial de cada cara. Si muestra cualquier imagen
pero no tiene texto propio ni del plugin, el menú marca «Sin texto» y el campo
permanece habilitado; escribir cambia inmediatamente la posición efectiva a
Abajo. Sin imagen, el texto o el nombre aparece centrado. Las carpetas y la tecla
de volver sin imagen propia colocan el texto debajo de su icono.
Los estados solo usan su texto propio. Elegir una posición la fija, sin opción de volver al automático.

«Sin texto» elegido oculta el texto propio, el nombre y el texto del plugin solo
en esa cara. El campo queda deshabilitado y muestra atenuado el texto guardado;
elegir otra posición lo recupera. Cambiar el estilo en una pestaña no cambia el
de la otra ni el de la cara base. El guardado envía las caras completas con la
revisión de origen para conservar los cambios de ambas.

## Actualizaciones de RAD

Ajustes → Actualizaciones funciona también sin conexión con el runtime o durante
recuperación. Entrar o abrir RAD no consulta Internet. Solo «Verificar
actualizaciones» inicia una consulta; salir invalida su respuesta y su candidato.
No hay notificaciones, temporizadores ni indicadores fuera de esta sección.
La versión actual de RAD permanece visible directamente, sin «Avanzado» ni otra
flecha para descubrirla.

Antes de consultar no se afirma que RAD esté actualizado. «Verificando…» es
transitorio; cada consulta termina únicamente en uno de estos tres resultados:

| Resultado | Texto | Acción |
|---|---|---|
| Error | «No se pudo verificar si hay actualizaciones.» | Verificar actualizaciones · Ver detalles |
| Sin versión superior | «No hay actualizaciones disponibles.» | Verificar actualizaciones |
| Versión superior elegible | «Hay una actualización disponible.» | Actualizar RAD, solo si la instalación está gestionada por el paquete oficial |

«Actualizar RAD» abre una confirmación dentro de Ajustes. Explica que RAD se
cerrará brevemente y dejará de controlar el Stream Deck mientras se instala. No
hay una descarga separada. Los borradores se conservan hasta que el usuario los
guarde o descarte; las operaciones pendientes deben terminar antes del relevo.
La descarga muestra progreso y permite cancelar antes del relevo sin detener RAD.

El resultado de una instalación solicitada se muestra en esta sección tras la
reapertura; los errores tienen «Ver detalles». No se confunden esos resultados con
los tres de la consulta, ni se afirma éxito por haber lanzado un proceso. La
confianza en GitHub oficial y sus límites están en
[ADR 0018](adr/0018-distribucion-y-actualizacion-de-la-instalacion.md).

## Checklist para cambios en la interfaz

- [ ] En el uso normal no aparecen IDs, códigos, rutas, bytes, nombres de procesos
      ni estados internos (S1).
- [ ] Los permisos e identificadores están en «Automatización» y los demás
      detalles en «Ver registro» o «Ver detalles» (S2).
- [ ] Cada error dice qué pasó en lenguaje llano y ofrece una acción (S3).
- [ ] Al usuario solo se le pide lo que el sistema no puede decidir (S4).
- [ ] Cada control aparece solo cuando se puede usar (S5).
- [ ] Todo texto visible sale del catálogo, o del manifest si es de un plugin, y
      existe en todos los idiomas disponibles.
