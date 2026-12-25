# agent-detection Specification

## Purpose

Permite al usuario saber qué CLI de agentes puede usar la app en su equipo, en qué versión y con qué estado de sesión, sin exponer datos de sus cuentas.

## Requirements

### Requirement: Agentes comprobados
The system SHALL comprobar siempre Claude, Codex, GitHub Copilot y OpenCode, y mostrar una entrada por cada uno en ese orden, esté o no instalado.

#### Scenario: Solo hay un agente instalado
- **WHEN** en el equipo solo está instalado Codex
- **THEN** se muestran cuatro entradas en el orden Claude, Codex, GitHub Copilot y OpenCode
- **AND** solo Codex aparece como instalado

### Requirement: Búsqueda fuera del PATH heredado
The system SHALL buscar cada CLI en el PATH heredado y, si no está ahí, en `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `~/.opencode/bin` y `~/.cargo/bin`, en ese orden. SHALL mostrar la ruta del primer ejecutable encontrado.

#### Scenario: App abierta desde el Finder
- **WHEN** el PATH heredado es `/usr/bin:/bin` y Claude está en `~/.local/bin/claude`
- **THEN** Claude aparece como instalado con esa ruta

#### Scenario: Archivo sin permiso de ejecución
- **WHEN** el único archivo llamado `codex` en las carpetas de búsqueda no es ejecutable
- **THEN** Codex aparece como no encontrado

### Requirement: Versión del agente
The system SHALL mostrar el número de versión que declara cada CLI instalada.

#### Scenario: Versión reconocida
- **WHEN** `codex --version` responde `codex-cli 0.179.0`
- **THEN** la versión mostrada es `0.179.0`

#### Scenario: Versión no reconocida
- **WHEN** la CLI termina bien pero su respuesta no contiene un número de versión
- **THEN** el agente aparece como instalado, sin versión y con un aviso de respuesta no reconocida

### Requirement: Estado de la sesión
The system SHALL mostrar la sesión como iniciada o no iniciada solo cuando la CLI lo indique expresamente. En cualquier otro caso SHALL mostrarla como desconocida.

#### Scenario: Sesión iniciada
- **WHEN** Claude declara que la sesión está iniciada
- **THEN** su sesión aparece como iniciada

#### Scenario: Sesión no iniciada
- **WHEN** `codex login status` responde `Not logged in`
- **THEN** la sesión de Codex aparece como no iniciada, sin aviso de error

#### Scenario: OpenCode no lista credenciales
- **WHEN** OpenCode devuelve una lista sin ninguna credencial
- **THEN** su sesión aparece como desconocida, sin aviso de error

#### Scenario: La CLI no ofrece la información
- **WHEN** GitHub Copilot está instalado
- **THEN** su sesión aparece como desconocida, sin aviso de error

### Requirement: Fallos aislados
The system SHALL limitar cada consulta de versión o sesión a una CLI a 10 segundos, y la de sus modelos a 15. El fallo o bloqueo de una CLI SHALL NOT impedir que se muestren los resultados de las demás.

#### Scenario: Una CLI se bloquea
- **WHEN** la consulta de sesión de OpenCode no termina en 10 segundos
- **THEN** OpenCode aparece como instalado, con sesión desconocida y un aviso de tiempo agotado
- **AND** los otros tres agentes muestran su resultado normal

#### Scenario: Una CLI termina con error
- **WHEN** `claude --version` termina con un código de error
- **THEN** Claude aparece como instalado, sin versión y con un aviso de fallo

#### Scenario: Una CLI deja un proceso en segundo plano
- **WHEN** una CLI termina pero deja abierto un proceso hijo que retiene su salida
- **THEN** la comprobación termina igualmente dentro del límite, con un margen de un segundo

### Requirement: Privacidad de la cuenta
The system SHALL NOT mostrar, registrar ni enviar a la interfaz correos, organizaciones, identificadores, credenciales ni la salida literal de las CLI.

#### Scenario: La CLI devuelve datos de la cuenta
- **WHEN** la respuesta de sesión de Claude incluye un correo y una organización
- **THEN** el resultado solo contiene el estado de la sesión

### Requirement: Repetir la comprobación
The system SHALL comprobar los agentes al entrar en «Agentes y cuentas» y permitir repetir la comprobación bajo petición. Mientras hay una comprobación en curso SHALL indicarlo e impedir iniciar otra.

#### Scenario: El usuario instala un agente con la app abierta
- **WHEN** el usuario instala OpenCode y pulsa «Volver a comprobar»
- **THEN** OpenCode pasa a aparecer como instalado

#### Scenario: Comprobación en curso
- **WHEN** hay una comprobación en curso
- **THEN** se muestra que está en curso y el botón está desactivado

#### Scenario: Falla la comprobación completa
- **WHEN** la app no puede completar la comprobación
- **THEN** se muestra un mensaje de error sin detalles técnicos y el botón vuelve a estar disponible
- **AND** se conservan los últimos resultados, si los había, mientras no se salga de la pantalla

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

### Requirement: Modelos de Codex y Copilot
The system SHALL ofrecer también los modelos que declaran Codex y GitHub Copilot para la cuenta del usuario.

#### Scenario: Copilot solo ofrece la elección automática
- **WHEN** la cuenta de Copilot solo permite `auto`
- **THEN** es la única opción de la lista de GitHub Copilot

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
