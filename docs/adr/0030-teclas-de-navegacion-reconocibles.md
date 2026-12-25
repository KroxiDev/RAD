# 0030 · Teclas de navegación reconocibles

**Aceptada el 2026-12-25.** Modifica la posición automática del texto de
[ADR 0022](0022-estilo-del-texto-y-documento-v7.md) solo para las entradas de
carpeta y los retornos que muestran su icono nativo.

Sin imagen propia, una carpeta se veía igual que cualquier tecla de texto y el
retorno mostraba «Return» en todos los idiomas. Ambos pasan a tener un icono
nativo: una carpeta y una flecha. La regla de ADR 0022 oculta el texto automático
cuando hay una imagen y no hay texto propio. Aplicada a las carpetas, dejaría
varias iguales sin forma de distinguirlas.

Con el icono nativo de carpeta o de retorno, el automático muestra el texto propio
o, si falta, el nombre, y lo coloca debajo del icono sin superponerlos. El retorno
que conserva el nombre con el que se crea, «Return», solo muestra la flecha. Ese
nombre se compara de forma literal: renombrarlo exactamente así no lo hace visible,
salvo que se elija una posición. Una posición elegida se respeta y, si falta texto
propio, también muestra el nombre. Con una imagen o un visual externo rigen las
reglas de ADR 0022.

La regla se calcula al mostrar la tecla en `rad-core` y su espejo en `rad-api`. El
documento sigue en v7 y no necesita migración. Cambia el aspecto de las carpetas
existentes sin imagen.

Se descartó ocultar siempre el nombre porque impide distinguir las carpetas, y
traducir el nombre guardado del retorno porque ataría el documento a un idioma.
