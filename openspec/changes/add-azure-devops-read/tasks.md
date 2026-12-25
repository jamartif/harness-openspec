## 1. Biblioteca `crates/work-items`

- [ ] 1.1 `Cargo.toml` (raíz) y `crates/work-items/{Cargo.toml,src/lib.rs,src/model.rs,src/html.rs,src/keychain.rs,src/azure.rs}`: modelo normalizado, conversión de HTML a texto, `SecretStore` con llavero de macOS (`security -i` por stdin con `-X`) y memoria, direcciones/remotos de Azure DevOps y cliente REST 7.1 de solo lectura con `/usr/bin/curl` sin redirecciones y con ocultación de secretos, con tests sobre servidor HTTP local y llavero temporal

## 2. Puente (después de 1)

- [ ] 2.1 `src-tauri/{Cargo.toml,src/work_items.rs,src/projects.rs,src/runs.rs,src/commands.rs,src/main.rs,src/lib.rs,src/test_support.rs}`: `azure_devops` en `Project` sin credenciales, limpieza del llavero al quitar o desconectar y comandos `azure_devops_status`, `save_azure_devops`, `disconnect_azure_devops`, `search_azure_work_items` y `get_azure_work_item`, con tests

## 3. Interfaz (independiente de 1 y 2)

- [ ] 3.1 `ui/src/lib/{api.ts,api.commands.test.ts,AzureWorkItems.svelte,AzureWorkItems.test.ts,ProjectView.svelte,ProjectView.test.ts}` y `ui/src/App.svelte`: botón y panel «Importar de Azure DevOps», conexión/desconexión, búsqueda, vista previa, tipo sugerido y confirmación antes de sustituir un borrador escrito, con tests

## 4. Cierre

- [ ] 4.1 (Orquestador) `README.md` y `docs/PLAN.md`; verificación completa y prueba de extremo a extremo en la ventana contra un servidor local de Azure DevOps
