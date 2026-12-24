import type { Run, ScopeProposal, Scoping } from './api';
import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

export type ScopeSelection = { alternative: number; answers: string[] };

export const scopeChoiceField = (revision: number) =>
  `scope:${revision}:choice`;
export const scopeCommentField = (revision: number) =>
  `scope:${revision}:comment`;

/** Lo elegido y respondido: el borrador o, si no hay, la recomendada. */
export function loadScopeSelection(
  runId: string,
  scoping: Scoping,
): ScopeSelection {
  const { proposal } = scoping;
  let saved: Partial<ScopeSelection> = {};
  try {
    const parsed: unknown = JSON.parse(
      getRunDraft(runId, scopeChoiceField(scoping.revision)) || '{}',
    );
    if (typeof parsed === 'object' && parsed !== null) saved = parsed;
  } catch {
    // Borrador ilegible: se empieza de cero.
  }
  const alternative =
    typeof saved.alternative === 'number' &&
    proposal.alternatives[saved.alternative]
      ? saved.alternative
      : proposal.recommended;
  return {
    alternative,
    answers: proposal.questions.map((_, index) => {
      const answer = saved.answers?.[index];
      return typeof answer === 'string' ? answer : '';
    }),
  };
}

export function saveScopeSelection(
  runId: string,
  revision: number,
  selection: ScopeSelection,
): void {
  setRunDraft(runId, scopeChoiceField(revision), JSON.stringify(selection));
}

export function clearScopeDrafts(runId: string, revision: number): void {
  clearRunDraft(runId, scopeChoiceField(revision));
  clearRunDraft(runId, scopeCommentField(revision));
}

/** El comentario para pedir otro alcance, con lo ya decidido. */
export function scopeChangeComment(
  comment: string,
  proposal: ScopeProposal,
  selection: ScopeSelection,
): string {
  const extra: string[] = [];
  const preferred = proposal.alternatives[selection.alternative];
  if (preferred && selection.alternative !== proposal.recommended) {
    extra.push(`Alternativa preferida: ${preferred.name}`);
  }
  const answers = proposal.questions.flatMap((item, index) => {
    const answer = selection.answers[index]?.trim() ?? '';
    return answer === '' ? [] : [`- ${item.question}: ${answer}`];
  });
  if (answers.length > 0) extra.push('Respuestas:', ...answers);
  return extra.length === 0
    ? comment.trim()
    : `${comment.trim()}\n\n${extra.join('\n')}`;
}

const oneLine = (text: string) => text.replace(/\s+/g, ' ').trim();

/** El documento «Alcance aprobado», o `null` si no se ha aprobado. */
export function approvedScope(run: Run): string | null {
  const scoping = run.scoping;
  if (!scoping?.decision) return null;
  const { proposal, decision } = scoping;
  const list = (items: string[]) =>
    items.map((item) => `- ${oneLine(item)}`).join('\n');
  const blocks = ['## Para qué', proposal.goal];
  blocks.push('## Qué incluye', list(proposal.included));
  if (proposal.excluded.length > 0) {
    blocks.push('## Qué deja fuera', list(proposal.excluded));
  }
  const chosen = proposal.alternatives[decision.alternative];
  if (chosen) {
    blocks.push(
      '## Cómo hacerlo',
      `**${oneLine(chosen.name)}**`,
      chosen.description,
      `Lo que se gana y se pierde: ${chosen.tradeoffs}`,
    );
  }
  if (proposal.questions.length > 0) {
    blocks.push(
      '## Respuestas',
      list(
        proposal.questions.map((item, index) => {
          const answer = decision.answers[index]?.trim();
          return `${item.question}: ${answer || `vale la suposición: ${item.assumption}`}`;
        }),
      ),
    );
  }
  if (decision.comment.trim() !== '') {
    blocks.push('## Comentario', decision.comment);
  }
  const amendments = scoping.amendments ?? [];
  if (amendments.length > 0) {
    blocks.push('## Cambios pedidos después', ...amendments);
  }
  return blocks.join('\n\n');
}
