# 0032 · Teclas no disponibles, parciales y con la imagen rota

**Aceptada el 2026-12-25.** Reemplaza la marca roja de una fuente no disponible que
fijó [ADR 0021](0021-estados-de-visuales-y-documento-v6.md).

La X roja aparecía por tres causas distintas: un plugin ausente, una fuente que no
responde y una imagen propia que no cargó. En los dos últimos casos la tecla podía
seguir funcionando, así que la marca no decía si valía la pena tocarla. Además, doce
píxeles en una esquina no se distinguen de lejos.

**Una tecla se apaga solo si tocarla ahora no haría nada.** Authority calcula una
única clasificación, `Usability`, que usan el deck y la API:

- **No disponible:** falta el ejecutor de alguna acción, porque RAD rechaza el plan
  entero, o la fuente del visual no responde y el plan no puede empezar. La cara
  queda en gris y con poca luz, sin marcas. Al tocarla aparece un símbolo durante 3 s
  en lugar del aviso de fallo.
- **Parcial:** la fuente no responde, pero algún paso se ejecutaría. La tecla sigue
  encendida, con un triángulo ámbar.
- **Imagen rota:** la tecla funciona. Muestra una imagen tachada con su nombre, o el
  icono del plugin, y el mismo triángulo.

La clasificación es solo presentación. La admisión no la consulta y cada pulsación se
intenta igual que antes: el dato puede llegar tarde y la acción podría funcionar.

Un plugin puede informar que no está disponible en cada suscripción, antes de
conectarse, y entrar en una carpeta crea suscripciones nuevas. Para evitar el
parpadeo, el último valor de cada tecla se conserva hasta la primera observación o
durante 1 s. Una tecla sin valor anterior empieza encendida.

La relación entre la fuente y las acciones se deduce del plugin que comparten el
visual y el paso, sin ampliar el contrato de plugins. A cambio, una acción con
apariencia manual no sabe que su fuente está cerrada: la tecla sigue encendida y
falla con el borde rojo.

Se descartaron dos opciones. El símbolo permanente llena de rojo una carpeta entera
cuando se cierra OBS, y apagar también las teclas parciales oculta que tocarlas sirve.
