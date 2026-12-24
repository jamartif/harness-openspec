# agent-isolation Specification

## Purpose

Limitar lo que un agente puede leer y modificar mientras trabaja, para que un error suyo o un texto malicioso del repositorio no alcance secretos, archivos ajenos ni el repositorio del usuario.

## Requirements

### Requirement: Agentes sin terminal
The system SHALL lanzar a los agentes sin herramientas para ejecutar comandos. Solo el implementador SHALL poder editar archivos.

#### Scenario: Función de lectura
- **WHEN** trabaja el redactor o un revisor
- **THEN** no dispone de herramientas de escritura ni de terminal

### Requirement: Límites de la copia
The system SHALL retirar de la copia, mientras trabaja un agente, `.git`, los archivos `.env`, la configuración de agentes del repositorio y todo enlace simbólico que lleve fuera de ella, y restaurarlos después.

#### Scenario: Enlace hacia fuera
- **WHEN** la copia contiene un enlace simbólico a una carpeta externa
- **THEN** el agente no puede leer ni escribir a través de él
- **AND** el enlace vuelve a existir cuando termina el agente

#### Scenario: Cierre con los enlaces retirados
- **WHEN** el motor se cierra mientras los enlaces están retirados
- **THEN** se restauran al reanudar

### Requirement: Archivos protegidos
The system SHALL descartar los cambios del implementador dentro de `openspec/`, así como los enlaces simbólicos que cree.

#### Scenario: Secreto en un archivo de entorno
- **WHEN** la copia contiene un archivo `.env` y el agente lo lee o busca texto en la carpeta
- **THEN** no obtiene su contenido

#### Scenario: Configuración hostil en el repositorio
- **WHEN** el repositorio incluye una configuración de OpenCode que permite la terminal
- **THEN** el agente trabaja sin terminal

#### Scenario: El implementador edita la especificación
- **WHEN** el implementador modifica un archivo de `openspec/`
- **THEN** ese cambio se deshace y se registra un aviso
- **AND** el resto de la tarea se conserva

### Requirement: Revisores sin contexto previo
The system SHALL dar a cada revisor una sesión nueva en una carpeta temporal que contiene solo los archivos permitidos para su función.

#### Scenario: Ruta elegida por el modelo
- **WHEN** una tarea nombra un archivo que no pertenece al repositorio
- **THEN** su contenido no se copia ni se envía a ningún revisor

#### Scenario: Revisor de comprensión
- **WHEN** se revisa la comprensión de la propuesta
- **THEN** su carpeta contiene solo los documentos del cambio
- **AND** no contiene código, instrucciones del proyecto ni datos de git

### Requirement: Entorno filtrado
The system SHALL lanzar agentes y comprobaciones con una lista cerrada de variables de entorno, sin las que contengan secretos.

#### Scenario: Credencial en el entorno
- **WHEN** el entorno de la app contiene `AWS_SECRET_ACCESS_KEY`
- **THEN** ni los agentes ni las comprobaciones la reciben

### Requirement: Sin procesos olvidados
The system SHALL terminar, al acabar o cancelar cada llamada, los procesos que haya dejado en su grupo, y devolver el control dentro del límite de tiempo.

#### Scenario: Proceso en segundo plano
- **WHEN** un comando termina y deja un proceso hijo con la salida abierta
- **THEN** ese proceso se termina
- **AND** la salida ya escrita se conserva
