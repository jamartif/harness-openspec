## MODIFIED Requirements

### Requirement: Evidencia de un bug
The system SHALL mostrar el diagnóstico al aprobar la propuesta de un bug, y al aprobar el resultado la salida del test que fallaba antes del arreglo junto a su estado final. Si ese test cambió después, SHALL avisar de que la salida guardada ya no demuestra el arreglo, en lugar de mostrarla.

#### Scenario: Aprobar el diagnóstico
- **WHEN** la propuesta de un bug está lista
- **THEN** se ven lo que ocurre, lo esperado y por qué antes que el resto
- **AND** la causa en el código se abre en el mismo lugar

#### Scenario: Sin reproducción
- **WHEN** la propuesta no incluye un test que reproduzca el bug
- **THEN** se avisa junto a la decisión, con el motivo, al aprobar la propuesta y el resultado

#### Scenario: Aprobar el arreglo
- **WHEN** el resultado de un bug reproducido está listo
- **THEN** se ven la salida del fallo anterior y que las mismas comprobaciones pasan ahora
