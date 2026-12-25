import { describe, expect, it } from 'vitest';
import { otherBranchMentioned } from './branches';

const RUN = 'harness/20261225-090854-ecf3';
const all = ['main', 'dev', 'feature/x', 'feature/x-2', RUN];

describe('otherBranchMentioned', () => {
  it.each([
    [`usa la rama https://github.com/a/b/tree/${RUN}`, RUN],
    [`Parte de ${RUN}.`, RUN],
    ['parte de la rama dev, por favor', 'dev'],
    ['desde la rama «dev»', 'dev'],
    ['https://github.com/a/b/tree/dev', 'dev'],
    ['continúa feature/x-2', 'feature/x-2'],
    ['continúa `feature/x`', 'feature/x'],
  ])('%s', (text, expected) => {
    expect(otherBranchMentioned(text, all, 'main')).toBe(expected);
  });

  it.each([
    'Cambia el servidor dev',
    'Cambia la ruta feature/x.ts',
    'Cambia feature/xyz',
    'Cambia mi-feature/x',
    'Cambia el color',
    '',
  ])('no confunde «%s»', (text) => {
    expect(otherBranchMentioned(text, all, 'main')).toBeNull();
  });

  it('no avisa si nombra también la elegida', () => {
    expect(
      otherBranchMentioned(`Lleva a ${RUN} lo de feature/x`, all, RUN),
    ).toBeNull();
  });
});
