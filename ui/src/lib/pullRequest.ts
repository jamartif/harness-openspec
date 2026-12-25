import type { PullRequestInfo, Pushed } from './api';

export const PULL_REQUEST_TITLE_MAX = 256;
export const PULL_REQUEST_BODY_MAX = 60_000;

export function isGitHubPullRequestLink(
  url: string | null | undefined,
): boolean {
  return typeof url === 'string' && url.startsWith('https://github.com/');
}

export function isGitHubPushed(pushed: Pushed | null | undefined): boolean {
  return isGitHubPullRequestLink(pushed?.links?.pullRequest);
}

export function pullRequestStateText(
  pr: Pick<PullRequestInfo, 'state' | 'draft'>,
): string {
  if (pr.state === 'merged') return 'Fusionada';
  if (pr.state === 'closed') return 'Cerrada';
  return pr.draft ? 'Borrador' : 'Abierta';
}

function joinPhrases(parts: string[]): string {
  if (parts.length <= 1) return parts[0] ?? '';
  if (parts.length === 2) return `${parts[0]} y ${parts[1]}`;
  return `${parts.slice(0, -1).join(', ')} y ${parts[parts.length - 1]}`;
}

export function pullRequestChecksText(
  checks: PullRequestInfo['checks'] | null | undefined,
): string {
  if (!checks) return '';
  const counts: [number, string, string][] = [
    [checks.passed ?? 0, 'pasa', 'pasan'],
    [checks.pending ?? 0, 'está en marcha', 'están en marcha'],
    [checks.failed?.length ?? 0, 'falla', 'fallan'],
  ];
  const parts = counts
    .filter(([count]) => count > 0)
    .map(([count, one, many], index) => {
      const noun = count === 1 ? ' comprobación' : ' comprobaciones';
      return `${count}${index === 0 ? noun : ''} ${count === 1 ? one : many}`;
    });
  return joinPhrases(parts);
}

export function pullRequestReviewText(
  review: PullRequestInfo['review'],
): string {
  switch (review) {
    case 'approved':
      return 'Aprobada';
    case 'changesRequested':
      return 'Piden cambios';
    case 'required':
      return 'Falta la revisión';
    default:
      return '';
  }
}

export function pullRequestSummary(
  pr: Pick<PullRequestInfo, 'state' | 'draft' | 'checks' | 'review'>,
): string {
  return [
    pullRequestStateText(pr),
    pullRequestChecksText(pr.checks),
    pullRequestReviewText(pr.review),
  ]
    .filter((part) => part !== '')
    .join(' · ');
}

export function pullRequestTitleError(title: string): string | null {
  return [...title].length > PULL_REQUEST_TITLE_MAX
    ? `El título no puede superar los ${PULL_REQUEST_TITLE_MAX} caracteres.`
    : null;
}

export function pullRequestBodyError(body: string): string | null {
  return [...body].length > PULL_REQUEST_BODY_MAX
    ? 'La descripción no puede superar los 60.000 caracteres.'
    : null;
}

export function canCreatePullRequest(title: string, body: string): boolean {
  return (
    title.trim() !== '' &&
    pullRequestTitleError(title) === null &&
    pullRequestBodyError(body) === null
  );
}
