## 1. Biblioteca y motor

- [ ] 1.1 `crates/skills/` y `Cargo.toml`/`Cargo.lock` de la raíz: descubrir, leer, medir y avisar, con tests sobre carpetas temporales
- [ ] 1.2 `crates/core/{Cargo.toml,src/model.rs,src/store.rs,src/prompts.rs,src/lib.rs,src/engine/*.rs,examples/run.rs,tests/}`: skills en la ejecución y en los encargos que las reciben, con tests

## 2. Puente (después de 1)

- [ ] 2.1 `src-tauri/{Cargo.toml,src/skills.rs,src/projects.rs,src/runs.rs,src/commands.rs,src/main.rs,src/lib.rs,src/error.rs,src/test_support.rs}`: copias, skills propias, comandos y `start_run`, con tests

## 3. Interfaz (independiente de 1 y 2)

- [ ] 3.1 `ui/src/lib/{api.ts,skills.ts,ProjectSkills.svelte,SkillDetail.svelte,OwnSkillForm.svelte,ProjectView.svelte}` y `ui/src/App.svelte`: pantalla y navegación, con tests
- [ ] 3.2 `ui/src/lib/{ProjectView,RunView,DeliveredSummary}.svelte`: elegir en la petición y verlas en la ejecución, con tests

## 4. Cierre

- [ ] 4.1 (Orquestador) `README.md` y `docs/PLAN.md`; una skill real en dos CLI distintas desde la ventana
