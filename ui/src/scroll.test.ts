import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const root = dirname(fileURLToPath(import.meta.url));

describe('desplazamiento', () => {
  // Un elemento absoluto dentro de un panel sin posición se coloca respecto a la
  // ventana y le añade una zona vacía por la que se desplaza todo.
  it('cada panel que se desplaza contiene a sus elementos absolutos', () => {
    const files = readdirSync(root, { recursive: true, encoding: 'utf8' })
      .filter((file) => /\.(svelte|css)$/.test(file));
    let panels = 0;
    for (const file of files) {
      const source = readFileSync(join(root, file), 'utf8');
      for (const [rule, body] of source.matchAll(/[^{}]*\{([^{}]*)\}/g)) {
        if (!/overflow(-y)?:\s*auto/.test(body)) continue;
        panels += 1;
        expect(body, `${file}: ${rule}`).toMatch(
          /position:\s*(relative|fixed|absolute|sticky)/,
        );
      }
    }
    expect(panels).toBeGreaterThan(5);
  });
});
