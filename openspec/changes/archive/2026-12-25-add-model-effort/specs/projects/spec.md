## MODIFIED Requirements

### Requirement: Modelo de refuerzo
The system SHALL permitir elegir en cada proyecto un modelo de refuerzo opcional, distinto del que implementa o igual con otro esfuerzo.

#### Scenario: Elegir refuerzo
- **WHEN** el usuario activa el refuerzo y elige un modelo
- **THEN** las ejecuciones nuevas lo usan si una tarea falla dos veces

#### Scenario: Mismo modelo
- **WHEN** el refuerzo elegido es el mismo modelo que implementa, con el mismo esfuerzo
- **THEN** no se guarda y se pide otro

#### Scenario: Mismo modelo con más esfuerzo
- **WHEN** el refuerzo es el mismo modelo que implementa con otro esfuerzo
- **THEN** se guarda y se usa como refuerzo

## ADDED Requirements

### Requirement: Elegir el esfuerzo
The system SHALL permitir elegir, junto al modelo de cada función, uno de los niveles de esfuerzo que declara la CLI para ese modelo. Por defecto SHALL usar el del modelo. SHALL NOT ofrecer niveles que no se sepa si admite.

#### Scenario: Elegir un nivel
- **WHEN** el modelo elegido admite varios niveles
- **THEN** el usuario puede elegir uno o dejar el del modelo

#### Scenario: Modelo sin niveles
- **WHEN** el modelo no declara niveles y no hay ninguno guardado
- **THEN** no se muestra el selector de esfuerzo

#### Scenario: Cambiar de modelo
- **WHEN** el nuevo modelo no admite el nivel elegido
- **THEN** vuelve al del modelo y se avisa

#### Scenario: Nivel guardado que ya no existe
- **WHEN** el nivel guardado no está entre los que declara la CLI
- **THEN** sigue elegido y se indica que no está disponible

#### Scenario: Cambiar el esfuerzo en una ejecución atascada
- **WHEN** una ejecución necesita ayuda y el usuario pulsa «Cambiar modelos»
- **THEN** también puede cambiar el esfuerzo
