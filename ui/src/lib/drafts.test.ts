import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clearProjectDraft,
  clearProjectDrafts,
  clearRequestBranchDraft,
  clearRequestDraft,
  clearRequestKindDraft,
  clearRunDraft,
  clearRunDrafts,
  getProjectDraft,
  getRequestBranchDraft,
  getRequestDepthDraft,
  getRequestDraft,
  getRequestKindDraft,
  getRunDraft,
  hasRequestDepthDraft,
  setProjectDraft,
  setRequestDepthDraft,
  setRequestDraft,
  setRequestKindDraft,
  setRunDraft,
} from './drafts';

const STORAGE_KEY = 'harness-openspec:drafts';

beforeEach(() => {
  localStorage.clear();
  vi.restoreAllMocks();
});

describe('borradores', () => {
  it('guarda peticiones por proyecto sin mezclarlas', () => {
    setRequestDraft('p1', 'Cambio en el carrito');
    setRequestDraft('p2', 'Otro cambio');

    expect(getRequestDraft('p1')).toBe('Cambio en el carrito');
    expect(getRequestDraft('p2')).toBe('Otro cambio');

    clearRequestDraft('p1');
    expect(getRequestDraft('p1')).toBe('');
    expect(getRequestDraft('p2')).toBe('Otro cambio');
  });

  it('guarda el tipo de petición y lee como cambio un borrador antiguo', () => {
    setRequestDraft('p1', 'Texto antiguo');
    expect(getRequestKindDraft('p1')).toBe('change');

    setRequestKindDraft('p1', 'bug');
    expect(getRequestKindDraft('p1')).toBe('bug');
    expect(getRequestDraft('p1')).toBe('Texto antiguo');

    clearRequestKindDraft('p1');
    expect(getRequestKindDraft('p1')).toBe('change');
    expect(getRequestDraft('p1')).toBe('Texto antiguo');
  });

  it('guarda la rama elegida por proyecto y la borra al limpiarla', () => {
    setProjectDraft('p1', 'requestBranch', 'dev');
    expect(getRequestBranchDraft('p1')).toBe('dev');
    clearRequestBranchDraft('p1');
    expect(getRequestBranchDraft('p1')).toBe('');
  });

  it('distingue la profundidad sin borrador de la guardada como rápida', () => {
    expect(hasRequestDepthDraft('p1')).toBe(false);
    expect(getRequestDepthDraft('p1')).toBe('quick');

    setRequestDepthDraft('p1', 'quick');
    expect(hasRequestDepthDraft('p1')).toBe(true);
    expect(getRequestDepthDraft('p1')).toBe('quick');

    setRequestDepthDraft('p1', 'full');
    expect(hasRequestDepthDraft('p1')).toBe(true);
    expect(getRequestDepthDraft('p1')).toBe('full');
  });

  it('separa borradores de proyecto y de ejecución', () => {
    setProjectDraft('id1', 'request', 'Petición');
    setRunDraft('id1', 'specComment', 'Comentario');

    expect(getProjectDraft('id1', 'request')).toBe('Petición');
    expect(getRunDraft('id1', 'specComment')).toBe('Comentario');

    clearRunDraft('id1', 'specComment');
    expect(getRunDraft('id1', 'specComment')).toBe('');
    expect(getProjectDraft('id1', 'request')).toBe('Petición');
  });

  it('guarda varios campos por identificador y los limpia por ámbito', () => {
    setProjectDraft('p1', 'request', 'Uno');
    setProjectDraft('p1', 'config', '{"name":"x"}');
    setRunDraft('r1', 'comment', 'Dos');

    clearProjectDrafts('p1');
    expect(getProjectDraft('p1', 'request')).toBe('');
    expect(getProjectDraft('p1', 'config')).toBe('');
    expect(getRunDraft('r1', 'comment')).toBe('Dos');

    clearRunDrafts('r1');
    expect(getRunDraft('r1', 'comment')).toBe('');
  });

  it('borra el campo al guardar un texto vacío', () => {
    setRequestDraft('p1', 'Algo');
    setRequestDraft('p1', '');
    expect(getRequestDraft('p1')).toBe('');
    expect(localStorage.getItem(STORAGE_KEY)).toBe(
      JSON.stringify({ projects: {}, runs: {} }),
    );
  });

  it('persiste entre lecturas como tras recargar la ventana', () => {
    setRunDraft('r1', 'comment', 'Texto sin enviar');
    expect(getRunDraft('r1', 'comment')).toBe('Texto sin enviar');
    expect(localStorage.getItem(STORAGE_KEY)).toContain('Texto sin enviar');
  });

  it('tolera datos dañados en localStorage', () => {
    localStorage.setItem(STORAGE_KEY, '{no es json');
    expect(getRequestDraft('p1')).toBe('');
    expect(getRunDraft('r1', 'comment')).toBe('');

    expect(() => setRequestDraft('p1', 'Nuevo')).not.toThrow();
    expect(getRequestDraft('p1')).toBe('Nuevo');
  });

  it('ignora entradas con forma incorrecta o valores que no son texto', () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        projects: {
          p1: { request: 42, config: 'Válido' },
          p2: 'no es un objeto',
          p3: ['tampoco'],
        },
        runs: [],
      }),
    );

    expect(getProjectDraft('p1', 'request')).toBe('');
    expect(getProjectDraft('p1', 'config')).toBe('Válido');
    expect(getProjectDraft('p2', 'request')).toBe('');
    expect(getRunDraft('r1', 'comment')).toBe('');
  });

  it('tolera que localStorage no esté disponible o lance errores', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('sin acceso');
    });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('sin espacio');
    });

    expect(getRequestDraft('p1')).toBe('');
    expect(() => setRequestDraft('p1', 'Texto')).not.toThrow();
    expect(() => clearProjectDraft('p1', 'request')).not.toThrow();

    vi.restoreAllMocks();
    vi.stubGlobal('localStorage', undefined);
    expect(getRequestDraft('p1')).toBe('');
    expect(() => setRunDraft('r1', 'comment', 'Texto')).not.toThrow();
    expect(getRunDraft('r1', 'comment')).toBe('');
    vi.unstubAllGlobals();
  });
});
