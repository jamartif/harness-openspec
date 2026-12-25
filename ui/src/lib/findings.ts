import type { Finding, Review } from './api';
import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

export type FindingsTarget = 'spec' | 'code';

const field = (target: FindingsTarget) => `findings:${target}`;

export const FINDING_SOURCE_KEY = '__reviewFindingSource';

type SourcedFinding = Finding & { [FINDING_SOURCE_KEY]?: string };

export function findingKey(finding: Finding): string {
  const source = (finding as SourcedFinding)[FINDING_SOURCE_KEY];
  const content = [finding.quote, finding.problem, finding.suggestion];
  return JSON.stringify(source ? [source, ...content] : content);
}

const lastRound = (reviews: Review[]) =>
  Math.max(0, ...reviews.map((review) => review.round));

/** Lo marcado, solo si es de la misma ronda. */
export function loadMarked(
  runId: string,
  target: FindingsTarget,
  reviews: Review[],
): string[] {
  try {
    const saved = JSON.parse(getRunDraft(runId, field(target))) as {
      round?: unknown;
      keys?: unknown;
    };
    if (saved.round !== lastRound(reviews) || !Array.isArray(saved.keys)) {
      return [];
    }
    return saved.keys.filter((key) => typeof key === 'string');
  } catch {
    return [];
  }
}

export function saveMarked(
  runId: string,
  target: FindingsTarget,
  reviews: Review[],
  keys: string[],
): void {
  if (keys.length === 0) clearMarked(runId, target);
  else {
    setRunDraft(
      runId,
      field(target),
      JSON.stringify({ round: lastRound(reviews), keys }),
    );
  }
}

export function clearMarked(runId: string, target: FindingsTarget): void {
  clearRunDraft(runId, field(target));
}

/** Un solo comentario: el texto del usuario y los hallazgos marcados. */
export function commentWithFindings(
  comment: string,
  findings: Finding[],
): string {
  const text = comment.trim();
  if (findings.length === 0) return text;
  const list = [
    'Corrige también estos hallazgos de la revisión:',
    ...findings.map((finding) => {
      const line = `- Cita: «${finding.quote}». Problema: ${finding.problem}`;
      return finding.suggestion.trim() === ''
        ? line
        : `${line} Sugerencia: ${finding.suggestion}`;
    }),
  ].join('\n');
  return text === '' ? list : `${text}\n\n${list}`;
}
