import { describe, expect, it } from 'vitest';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

function collectSvelteFiles(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const full = join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...collectSvelteFiles(full));
    } else if (entry.isFile() && entry.name.endsWith('.svelte')) {
      files.push(full);
    }
  }
  return files;
}

describe('seguridad de la interfaz', () => {
  it('ningún componente .svelte incluye HTML sin escapar', () => {
    const srcDirectory = resolve(process.cwd(), 'src');
    const files = collectSvelteFiles(srcDirectory);
    expect(files.length).toBeGreaterThan(0);
    for (const file of files) {
      expect(readFileSync(file, 'utf8'), file).not.toContain('{@html');
    }
  });
});
