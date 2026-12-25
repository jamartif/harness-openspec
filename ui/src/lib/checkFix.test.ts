import { describe, expect, it } from 'vitest';
import { knownFix } from './checkFix';

describe('knownFix', () => {
  it.each([
    ['cargo fmt --all --check', 'cargo fmt --all'],
    ['cargo fmt --all -- --check', 'cargo fmt --all'],
    ['cargo fmt --check', 'cargo fmt'],
    ['cd ui && cargo fmt --all --check', 'cd ui && cargo fmt --all'],
  ])('quita --check de cargo fmt en «%s»', (command, expected) => {
    expect(knownFix(command)).toBe(expected);
  });

  it.each([
    ['prettier --check .', 'prettier --write .'],
    ['prettier -c src', 'prettier --write src'],
    ['npx prettier --check .', 'npx prettier --write .'],
    [
      'cd ui && npx prettier --check .',
      'cd ui && npx prettier --write .',
    ],
    ['pnpm exec prettier --check .', 'pnpm exec prettier --write .'],
    ['yarn prettier -c .', 'yarn prettier --write .'],
    ['bunx prettier --check src', 'bunx prettier --write src'],
  ])('cambia prettier por --write en «%s»', (command, expected) => {
    expect(knownFix(command)).toBe(expected);
  });

  it.each([
    ['black --check .', 'black .'],
    ['ruff format --check src', 'ruff format src'],
    ['dart format --set-exit-if-changed lib', 'dart format lib'],
    ['terraform fmt -check -recursive', 'terraform fmt -recursive'],
  ])('quita la opción de comprobación en «%s»', (command, expected) => {
    expect(knownFix(command)).toBe(expected);
  });

  it.each([
    'cargo clippy',
    'eslint .',
    'cargo fmt --check | tee x',
    'cargo fmt',
    'npm run format:check',
    '',
    '   ',
    'prettier --write .',
    'black .',
    'cargo fmt --check && echo ok',
    'cargo fmt --check; echo ok',
    'cargo fmt --check &',
    'cargo fmt --check $(echo x)',
    'cargo fmt --check `echo x`',
    'cargo fmt --check > out.txt',
    'cargo fmt --check < in.txt',
    'cd ui && prettier --check . | cat',
    'cd ui && cargo fmt --check && echo ok',
    'cd ui; cargo fmt --check',
  ])('no propone arreglo para «%s»', (command) => {
    expect(knownFix(command)).toBeNull();
  });
});
