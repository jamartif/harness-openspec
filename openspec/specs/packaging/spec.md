# packaging Specification

## Purpose

Construir la app de macOS con una firma íntegra y actualizarla sin perder la que ya funciona.

## Requirements

### Requirement: Paquete íntegro
The system SHALL producir una app de macOS cuya firma cubra el ejecutable, `Info.plist` y los recursos.

#### Scenario: Paquete recién construido
- **WHEN** se comprueba con `codesign --verify --deep --strict`
- **THEN** la comprobación termina sin errores

### Requirement: Permisos explicados
The system SHALL explicar en español para qué pide acceso a Documentos, Escritorio, Descargas, discos externos y discos de red.

#### Scenario: Proyecto en Documentos
- **WHEN** macOS pide permiso para que la app lea la carpeta Documentos
- **THEN** el aviso muestra el motivo

### Requirement: Actualización de la app
El script de empaquetado SHALL sustituir la app solo cuando la nueva esté construida y comprobada, y SHALL conservar únicamente la versión anterior. SHALL NOT tocar los datos de la app.

#### Scenario: Primera vez
- **WHEN** no hay ninguna app en el destino
- **THEN** se coloca la nueva y no queda ninguna «anterior»

#### Scenario: Actualización repetida
- **WHEN** se actualiza dos veces seguidas
- **THEN** quedan la última y la inmediatamente anterior, sin carpetas temporales

#### Scenario: Construcción o firma fallida
- **WHEN** falla la construcción o el paquete no supera la comprobación
- **THEN** el script termina con error y las apps del destino no cambian

#### Scenario: Sustitución interrumpida
- **WHEN** falla o se interrumpe la sustitución antes de colocar la app nueva
- **THEN** el destino vuelve a tener la app y la «anterior» que había

#### Scenario: App abierta
- **WHEN** la app del destino está en ejecución
- **THEN** el script pide cerrarla, termina con error y no la sustituye

### Requirement: DMG al publicar una versión
Al publicar una release en GitHub, the system SHALL construir un DMG con la app y adjuntarlo a esa release junto con su SHA-256. SHALL comprobar antes la firma, el identificador y la versión de la app que contiene.

#### Scenario: Release publicada
- **WHEN** se publica la release `v1.0.0` y la versión de la app es 1.0.0
- **THEN** la release recibe el DMG y su SHA-256

#### Scenario: Etiqueta distinta de la versión
- **WHEN** la etiqueta no es `v` seguida de la versión de la app
- **THEN** termina con error antes de construir y no adjunta nada

#### Scenario: Borrador
- **WHEN** la release se guarda como borrador
- **THEN** no se construye nada
