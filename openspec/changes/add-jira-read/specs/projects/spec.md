## MODIFIED Requirements

### Requirement: Quitar un proyecto
The system SHALL permitir quitar un proyecto de la lista sin borrar su repositorio ni sus ejecuciones guardadas, salvo que haya una trabajando. Al quitarlo o al desconectar una integración externa, SHALL eliminar también del llavero las credenciales asociadas a ese proyecto.

#### Scenario: Volver a añadirlo
- **WHEN** el usuario quita un proyecto y lo añade otra vez
- **THEN** reaparecen sus ejecuciones anteriores

#### Scenario: Con una ejecución trabajando
- **WHEN** el usuario intenta quitar un proyecto con una ejecución en marcha
- **THEN** se rechaza y se pide pausarla antes

#### Scenario: Comprobación de especificaciones en marcha
- **WHEN** se están comprobando las especificaciones del proyecto
- **THEN** no se quita y se pide cancelar antes la comprobación

#### Scenario: Limpiar credencial al desconectar o quitar
- **WHEN** el usuario desconecta Azure DevOps o Jira, o quita el proyecto
- **THEN** se borra del llavero el token de esa integración, o los de todas al quitar el proyecto
