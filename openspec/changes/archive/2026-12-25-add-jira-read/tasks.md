## 1. Biblioteca

- [x] 1.1 `crates/work-items/src/{lib,http,model,azure,keychain,jira}.rs`: HTTP común, `key` y proveedor en el modelo, y cliente de solo lectura de Jira Cloud, con tests sobre servidor local

## 2. Puente (después de 1)

- [x] 2.1 `src-tauri/src/{work_items,projects,runs,commands,main,test_support}.rs`: `jira` en `Project`, almacenes por proveedor y comandos con proveedor, con tests

## 3. Interfaz (independiente de 1 y 2)

- [x] 3.1 `ui/src/lib/{api.ts,api.commands.test.ts,workItems.ts,WorkItems.svelte,WorkItems.test.ts,ProjectView.svelte,ProjectView.test.ts}` (sustituyen a `AzureWorkItems.svelte` y su test): panel con proveedor, formulario de Jira y los dos botones, con tests

## 4. Cierre

- [x] 4.1 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba en la ventana contra un servidor local de Jira
