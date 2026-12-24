## Why

La comprobación de este repositorio encontró 18 diferencias que siguen abiertas entre las especificaciones y el código. Quien confíe en esos textos se equivocaría.

## What Changes

- En dieciséis, el código es deliberado: se corrige la especificación. No cambia ninguna otra regla.
- «Uso» deja de atribuir a un modelo las llamadas de otro cuando se cambió de modelo tras un error del agente.
- La búsqueda en documentos relaciona «red» con «redes», «mes» con «meses» y «ley» con «leyes».

## Impact

`openspec/specs`, `crates/core/src/usage.rs` y `crates/knowledge/src/search.rs`.
