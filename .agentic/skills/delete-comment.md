# Revisar y retirar comentarios

Aplica el trinquete de [pruebas](../../docs/testing.md#comentarios) al repositorio
o a la ruta solicitada. Trabaja desde la raíz, guarda la revisión base y respeta
los cambios que ya estén en el checkout.

1. Ejecuta `python3 -B scripts/comment_lint.py --inventory`. Para obtener las
   ubicaciones originales de un commit añade `--revision <commit>`. Selecciona
   las rutas del encargo. Agrupa líneas contiguas sólo cuando explican la misma
   idea.
2. Lee cada grupo junto al código, sus consumidores y los ADR pertinentes.
   Clasifica según el [ADR 0027](../../docs/adr/0027-politica-de-comentarios.md)
   y registra ruta, líneas originales, categoría, acción y motivo. Para una
   **tautología**, localiza la información en el código o en el nombre del test y
   bórrala. Retira los descargos de pruebas. Contrasta los datos copiados u
   obsoletos con su fuente antes de retirarlos. Conserva la intención del test en
   su nombre o en la aserción.
3. Para un **workaround**, identifica la deuda concreta y el comportamiento que
   permitiría verificar su corrección. Busca la incidencia correspondiente.
   Cuando el encargo autorice publicarla, abre la que falte y registra su número
   antes de retirar el comentario.
4. Para una **decisión de UX**, comprueba que el motivo esté en la
   [norma de UX](../../docs/ux.md). Para una **decisión de diseño**, comprueba
   si el ADR de ese tema recoge tanto la decisión como el motivo.
   Completa ese ADR o registra uno nuevo según el [estándar documental](../../docs/documentation.md).
   Conserva las justificaciones de seguridad junto al `unsafe`, las restricciones
   externas, los invariantes de orden o concurrencia, el rustdoc de contrato y las
   directivas que cumplan el ADR 0027. Registra las justificaciones de seguridad
   sin etiqueta y los ejemplos ejecutables que requieran migrar su contrato.
5. Ejecuta el lint y la validación de [pruebas](../../docs/testing.md). Verifica
   que las ediciones conservaron literales, directivas y comportamiento. Compara
   ambos inventarios por ubicación. Informa líneas exclusivas retiradas y
   pendientes, comentarios en líneas con código, ADR e incidencias.
