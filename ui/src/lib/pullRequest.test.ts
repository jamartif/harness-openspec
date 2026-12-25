import { describe, expect, it } from 'vitest';
import {
  canCreatePullRequest,
  isGitHubPullRequestLink,
  isGitHubPushed,
  PULL_REQUEST_BODY_MAX,
  PULL_REQUEST_TITLE_MAX,
  pullRequestBodyError,
  pullRequestChecksText,
  pullRequestReviewText,
  pullRequestStateText,
  pullRequestSummary,
  pullRequestTitleError,
} from './pullRequest';

describe('pullRequest: GitHub y estado', () => {
  it('solo reconoce https://github.com/ como remoto de GitHub', () => {
    expect(isGitHubPullRequestLink('https://github.com/equipo/proyecto/pull/1')).toBe(true);
    expect(isGitHubPullRequestLink('https://github.com/equipo/proyecto/compare/main...harness/r1')).toBe(true);
    expect(isGitHubPullRequestLink('https://gitlab.com/equipo/proyecto/-/merge_requests/new')).toBe(false);
    expect(isGitHubPullRequestLink('https://dev.azure.com/equipo/proyecto/pullrequestcreate')).toBe(false);
    expect(isGitHubPullRequestLink('http://github.com/equipo/proyecto')).toBe(false);
    expect(isGitHubPullRequestLink('https://github.com.ejemplo.com/equipo/proyecto')).toBe(false);
    expect(isGitHubPullRequestLink(null)).toBe(false);
    expect(isGitHubPullRequestLink('')).toBe(false);
  });

  it('mira el enlace de pull request de la rama subida', () => {
    expect(
      isGitHubPushed({
        remote: 'origin',
        commit: 'abc',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://gitlab.com/equipo/proyecto/-/tree/harness/r1',
          pullRequest: 'https://github.com/equipo/proyecto/compare/main...harness/r1',
        },
      }),
    ).toBe(true);
    expect(
      isGitHubPushed({
        remote: 'origin',
        commit: 'abc',
        at: '2026-12-24T10:00:00Z',
        links: {
          branch: 'https://github.com/equipo/proyecto/tree/harness/r1',
          pullRequest: 'https://gitlab.com/equipo/proyecto/-/merge_requests/new',
        },
      }),
    ).toBe(false);
    expect(isGitHubPushed({ remote: 'origin', commit: 'abc', at: '', links: null })).toBe(false);
    expect(isGitHubPushed(null)).toBe(false);
  });

  it('nombra el estado también cuando es borrador', () => {
    expect(pullRequestStateText({ state: 'open', draft: false })).toBe('Abierta');
    expect(pullRequestStateText({ state: 'open', draft: true })).toBe('Borrador');
    expect(pullRequestStateText({ state: 'merged', draft: false })).toBe('Fusionada');
    expect(pullRequestStateText({ state: 'closed', draft: false })).toBe('Cerrada');
  });
});

describe('pullRequest: comprobaciones y revisión', () => {
  it('usa singular y plural correctos en las comprobaciones', () => {
    expect(
      pullRequestChecksText({ passed: 1, pending: 0, failed: [] }),
    ).toBe('1 comprobación pasa');
    expect(
      pullRequestChecksText({ passed: 3, pending: 1, failed: [] }),
    ).toBe('3 comprobaciones pasan y 1 está en marcha');
    expect(
      pullRequestChecksText({ passed: 0, pending: 1, failed: [] }),
    ).toBe('1 comprobación está en marcha');
    expect(
      pullRequestChecksText({ passed: 0, pending: 2, failed: [] }),
    ).toBe('2 comprobaciones están en marcha');
    expect(
      pullRequestChecksText({ passed: 0, pending: 0, failed: ['lint'] }),
    ).toBe('1 comprobación falla');
    expect(
      pullRequestChecksText({
        passed: 0,
        pending: 0,
        failed: ['lint', 'tests'],
      }),
    ).toBe('2 comprobaciones fallan');
    expect(
      pullRequestChecksText({
        passed: 1,
        pending: 2,
        failed: ['lint', 'tests'],
      }),
    ).toBe('1 comprobación pasa, 2 están en marcha y 2 fallan');
  });

  it('sin comprobaciones no dice nada', () => {
    expect(
      pullRequestChecksText({ passed: 0, pending: 0, failed: [] }),
    ).toBe('');
    expect(pullRequestChecksText(undefined)).toBe('');
  });

  it('nombra la revisión y omite lo que falta', () => {
    expect(pullRequestReviewText('approved')).toBe('Aprobada');
    expect(pullRequestReviewText('changesRequested')).toBe('Piden cambios');
    expect(pullRequestReviewText('required')).toBe('Falta la revisión');
    expect(pullRequestReviewText(null)).toBe('');
    expect(pullRequestReviewText(undefined)).toBe('');
  });

  it('une estado, comprobaciones y revisión con punto medio', () => {
    expect(
      pullRequestSummary({
        state: 'open',
        draft: false,
        checks: { passed: 3, pending: 1, failed: [] },
        review: 'approved',
      }),
    ).toBe('Abierta · 3 comprobaciones pasan y 1 está en marcha · Aprobada');

    expect(
      pullRequestSummary({
        state: 'merged',
        draft: false,
        checks: { passed: 0, pending: 0, failed: [] },
        review: null,
      }),
    ).toBe('Fusionada');

    expect(
      pullRequestSummary({
        state: 'open',
        draft: true,
        checks: { passed: 0, pending: 0, failed: [] },
        review: 'required',
      }),
    ).toBe('Borrador · Falta la revisión');

    expect(
      pullRequestSummary({
        state: 'closed',
        draft: false,
        checks: { passed: 0, pending: 0, failed: ['lint', 'tests'] },
        review: 'changesRequested',
      }),
    ).toBe('Cerrada · 2 comprobaciones fallan · Piden cambios');
  });
});

describe('pullRequest: límites del formulario', () => {
  it('acepta justo el límite y explica por encima', () => {
    const title = 'a'.repeat(PULL_REQUEST_TITLE_MAX);
    expect(pullRequestTitleError(title)).toBeNull();
    expect(pullRequestTitleError(`${title}a`)).toBe(
      'El título no puede superar los 256 caracteres.',
    );
    expect(pullRequestTitleError('😀'.repeat(PULL_REQUEST_TITLE_MAX))).toBeNull();
    expect(pullRequestTitleError('😀'.repeat(PULL_REQUEST_TITLE_MAX + 1))).toBe(
      'El título no puede superar los 256 caracteres.',
    );

    const body = 'b'.repeat(PULL_REQUEST_BODY_MAX);
    expect(pullRequestBodyError(body)).toBeNull();
    expect(pullRequestBodyError(`${body}b`)).toBe(
      'La descripción no puede superar los 60.000 caracteres.',
    );
  });

  it('no permite crear con título vacío o fuera de límites', () => {
    expect(canCreatePullRequest('', '')).toBe(false);
    expect(canCreatePullRequest('   \n ', 'Cuerpo')).toBe(false);
    expect(canCreatePullRequest('Título', '')).toBe(true);
    expect(
      canCreatePullRequest('a'.repeat(PULL_REQUEST_TITLE_MAX + 1), ''),
    ).toBe(false);
    expect(
      canCreatePullRequest('Título', 'b'.repeat(PULL_REQUEST_BODY_MAX + 1)),
    ).toBe(false);
  });
});
