import { describe, expect, it } from 'vitest';
import type { Check } from './api';
import { mergeSuggestions } from './suggestions';

function checks(...items: Array<[string, string]>): Check[] {
  return items.map(([name, command]) => ({ name, command }));
}

describe('mergeSuggestions', () => {
  it('añade al final lo que falta sin quitar ni cambiar lo escrito', () => {
    const current = {
      setup: ['  npm ci  ', ''],
      checks: checks(['lint', 'npm run lint'], ['', '']),
    };
    const suggestion = {
      setup: ['pnpm install --frozen-lockfile', 'npm ci'],
      checks: [
        { name: 'lint', command: 'npm run lint' },
        { name: 'tests', command: 'npm test' },
      ],
    };

    const result = mergeSuggestions(current, suggestion);

    expect(result.setup).toEqual([
      '  npm ci  ',
      '',
      'pnpm install --frozen-lockfile',
    ]);
    expect(result.checks).toEqual([
      { name: 'lint', command: 'npm run lint' },
      { name: '', command: '' },
      { name: 'tests', command: 'npm test' },
    ]);
    expect(result.offered).toBe(4);
    expect(result.added).toBe(2);
  });

  it('no duplica comandos comparando sin espacios en los extremos', () => {
    const current = {
      setup: ['npm ci'],
      checks: checks(['tests', ' npm test ']),
    };

    const result = mergeSuggestions(current, {
      setup: [' npm ci '],
      checks: [
        { name: 'tests', command: 'npm test' },
        { name: 'otro', command: 'npm test' },
      ],
    });

    expect(result.setup).toEqual(['npm ci']);
    expect(result.checks).toEqual(checks(['tests', ' npm test ']));
    expect(result.offered).toBe(3);
    expect(result.added).toBe(0);
  });

  it('no duplica dentro de la propia propuesta', () => {
    const result = mergeSuggestions(
      { setup: [], checks: [] },
      {
        setup: ['npm ci', 'npm ci '],
        checks: [
          { name: 'tests', command: 'npm test' },
          { name: 'pruebas', command: 'npm test ' },
        ],
      },
    );

    expect(result.setup).toEqual(['npm ci']);
    expect(result.checks).toEqual(checks(['tests', 'npm test']));
    expect(result.offered).toBe(4);
    expect(result.added).toBe(2);
  });

  it('renombra con el primer número libre desde 2 si el nombre existe', () => {
    const result = mergeSuggestions(
      {
        setup: [],
        checks: checks(
          ['tests', 'cargo test'],
          ['tests 2', 'cargo test --workspace'],
        ),
      },
      {
        setup: [],
        checks: [
          { name: 'tests', command: 'npm test' },
          { name: 'lint', command: 'npm run lint' },
        ],
      },
    );

    expect(result.checks).toEqual(
      checks(
        ['tests', 'cargo test'],
        ['tests 2', 'cargo test --workspace'],
        ['tests 3', 'npm test'],
        ['lint', 'npm run lint'],
      ),
    );
    expect(result.added).toBe(2);
  });

  it('renombra aunque la fila existente con ese nombre esté incompleta', () => {
    const result = mergeSuggestions(
      { setup: [], checks: checks(['tests', ''], ['', '']) },
      {
        setup: [],
        checks: [{ name: 'tests', command: 'npm test' }],
      },
    );

    expect(result.checks).toEqual(
      checks(['tests', ''], ['', ''], ['tests 2', 'npm test']),
    );
  });

  it('una fila vacía no cuenta como comando ni se borra', () => {
    const current = {
      setup: ['', '   '],
      checks: checks(['', ''], [' ', '  ']),
    };

    const result = mergeSuggestions(current, {
      setup: ['npm ci'],
      checks: [{ name: 'tests', command: 'npm test' }],
    });

    expect(result.setup).toEqual(['', '   ', 'npm ci']);
    expect(result.checks).toEqual(
      checks(['', ''], [' ', '  '], ['tests', 'npm test']),
    );
    expect(result.offered).toBe(2);
    expect(result.added).toBe(2);
  });

  it('ignora entradas vacías de la propuesta y cuenta lo ofrecido real', () => {
    const result = mergeSuggestions(
      { setup: [], checks: [] },
      {
        setup: ['', '  '],
        checks: [
          { name: 'vacía', command: '  ' },
          { name: 'tests', command: 'npm test' },
        ],
      },
    );

    expect(result.setup).toEqual([]);
    expect(result.checks).toEqual(checks(['tests', 'npm test']));
    expect(result.offered).toBe(1);
    expect(result.added).toBe(1);
  });

  it('una propuesta vacía no cambia nada', () => {
    const current = {
      setup: ['npm ci'],
      checks: checks(['tests', 'npm test']),
    };

    const result = mergeSuggestions(current, { setup: [], checks: [] });

    expect(result.setup).toEqual(current.setup);
    expect(result.checks).toEqual(current.checks);
    expect(result.offered).toBe(0);
    expect(result.added).toBe(0);
  });

  it('no muta las estructuras recibidas', () => {
    const current = {
      setup: ['npm ci'],
      checks: checks(['tests', 'npm test']),
    };
    const snapshot = JSON.parse(JSON.stringify(current));

    mergeSuggestions(current, {
      setup: ['npm install'],
      checks: [{ name: 'tests', command: 'npm run test' }],
    });

    expect(current).toEqual(snapshot);
  });

  it('conserva el arreglo de lo existente y completa el de los formateadores propuestos', () => {
    const current = {
      setup: [],
      checks: [
        {
          name: 'formato',
          command: 'cargo fmt --all --check',
          fix: 'cargo fmt --all',
        },
      ],
    };

    const result = mergeSuggestions(current, {
      setup: [],
      checks: [
        {
          name: 'ui',
          command: 'cd ui && npx prettier --check .',
        },
        {
          name: 'estilo',
          command: 'black --check .',
          fix: 'black --quiet .',
        },
        { name: 'tests', command: 'npm test' },
      ],
    });

    expect(result.checks).toEqual([
      {
        name: 'formato',
        command: 'cargo fmt --all --check',
        fix: 'cargo fmt --all',
      },
      {
        name: 'ui',
        command: 'cd ui && npx prettier --check .',
        fix: 'cd ui && npx prettier --write .',
      },
      { name: 'estilo', command: 'black --check .', fix: 'black --quiet .' },
      { name: 'tests', command: 'npm test' },
    ]);
  });
});
