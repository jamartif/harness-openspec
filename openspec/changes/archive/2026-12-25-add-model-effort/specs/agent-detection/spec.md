## MODIFIED Requirements

### Requirement: Modelos disponibles
The system SHALL obtener los modelos de cada CLI con la que puede trabajar preguntando al mismo ejecutable que usará para trabajar, sin enviar mensajes a ningún modelo ni datos del proyecto. El fallo de una CLI SHALL NOT impedir ver los modelos de las demás.

#### Scenario: Dos versiones instaladas
- **WHEN** hay dos versiones de Claude instaladas con listas distintas
- **THEN** se muestran los modelos de la que la app usa para trabajar

#### Scenario: Una CLI falla
- **WHEN** Claude no responde a tiempo y OpenCode sí
- **THEN** se ofrecen los modelos de OpenCode y se indica el problema de Claude

#### Scenario: Datos de la cuenta
- **WHEN** la respuesta de la CLI incluye datos de la cuenta
- **THEN** solo se usan los identificadores, los nombres y los niveles de esfuerzo de los modelos

## ADDED Requirements

### Requirement: Niveles de esfuerzo de cada modelo
The system SHALL obtener los niveles de esfuerzo que cada CLI declara para cada modelo, sin enviar mensajes a ningún modelo. SHALL distinguir un modelo que no admite niveles de uno del que no se sabe.

#### Scenario: Niveles distintos
- **WHEN** dos modelos de OpenCode declaran niveles distintos
- **THEN** cada uno tiene los suyos

#### Scenario: No se pueden saber
- **WHEN** la CLI da la lista de modelos pero no los niveles
- **THEN** los modelos se ofrecen igual, sin niveles

#### Scenario: Servidor temporal
- **WHEN** hace falta arrancar un servidor de la CLI para preguntar los niveles
- **THEN** solo escucha en el propio equipo, pide una contraseña de un solo uso y se cierra al terminar
