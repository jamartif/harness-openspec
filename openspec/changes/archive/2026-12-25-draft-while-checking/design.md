## Decisiones

1. **Las comprobaciones se quedan en `workspace/work`; quien lee es el que se muda.** Los compiladores guardan rutas absolutas: si se ejecutaran en otra carpeta, la implementación tendría que compilar desde cero y se perdería lo ganado.
2. **Copia de lectura.** `<run>/lectura` es otro `Workspace`, creado con `Workspace::create` a partir de `workspace/work` y la rama de la ejecución (así contiene la inicialización de OpenSpec), con una rama `lectura`. Se protege y se limpia igual que la copia de trabajo (`call_drafter` recibe este `Workspace`). Se borra al dejar de usarse, al descartar y al limpiar copias.
3. **`Run.baseline_pending: bool`** (`#[serde(default)]`, se omite si es falso). La fase de preparación hace todo lo de hoy, salvo ejecutar las comprobaciones cuando la petición es un cambio y el proyecto tiene alguna: entonces lo deja a `true`. En un bug las ejecuta como ahora.
4. **`PendingBaseline`** (módulo nuevo `engine/baseline.rs`): al empezar `scoping` o `drafting` con `baseline_pending`, después de restaurar la copia, crea la copia de lectura y lanza `run_checks` sobre `workspace/work` en una tarea de tokio con un `CancellationToken` hijo. `settle(run)` espera el resultado, lo guarda en `run.baseline`, pone `baseline_pending = false`, registra las que ya fallaban, reinicia la copia de trabajo a `head` avisando de lo que se descarta y borra la copia de lectura.
5. **Cuándo se espera.** Hasta que `settle` termine nadie escribe ni lee en `workspace/work`: en `drafting`, justo después de la primera respuesta del redactor (también si no es válida) y antes de leer las especificaciones vigentes; en `scoping`, antes de pasar a `AwaitingScope`. Los intentos posteriores usan la copia de trabajo, como hoy.
6. **Fallos.** Si la fase termina con error, se pausa o se cancela antes de `settle`, se cancelan las comprobaciones y se espera a que sus procesos mueran antes de volver. `baseline_pending` sigue a `true`, así que al reanudar se repiten las dos cosas. Que una comprobación falle no es un error, como hoy. Si `run_checks` devuelve un error, la ejecución pide ayuda con «No se pudieron ejecutar las comprobaciones», conservando las llamadas ya registradas.
7. **Sucesos**: «Comprobando el estado de partida mientras se prepara la propuesta» al lanzar; «Esperando a que terminen las comprobaciones de partida» solo si el agente acaba antes; «Estado de partida comprobado» al terminar.
8. **Ventana**: con `baselinePending`, la pestaña de comprobaciones dice «Se están comprobando mientras se prepara la propuesta.» en lugar de la lista vacía.
9. **Encargos** `draft.md` y `draft-bug.md`: en el punto de `specs`, «El texto de cada requisito, sin contar los escenarios, no puede pasar de 500 caracteres: lleva los casos a escenarios o divide el requisito.»

## Riesgos

- Una comprobación que consuma mucha memoria coincide ahora con una CLI abierta. La CLI apenas trabaja en el equipo mientras espera al modelo.
- La copia de lectura duplica el repositorio, sin dependencias instaladas, unos minutos.

## Descartado

- Lanzar al redactor también durante la preparación: ahorra poco y gasta una llamada si `npm ci` falla.
- Guardar el estado de partida de un commit para la siguiente petición: depende también de herramientas y dependencias del equipo, y un resultado viejo engaña.
