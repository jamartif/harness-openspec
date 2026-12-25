import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

export const ANSWERS_FIELD = 'answers:spec';

const oneLine = (text: string) => text.replace(/\s+/g, ' ').trim();

function readAnswers(runId: string): Record<string, string> {
  let parsed: unknown;
  try {
    parsed = JSON.parse(getRunDraft(runId, ANSWERS_FIELD) || '{}');
  } catch {
    return {};
  }
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    return {};
  }
  const result: Record<string, string> = {};
  for (const [question, answer] of Object.entries(parsed)) {
    if (typeof answer === 'string') result[question] = answer;
  }
  return result;
}

export function loadAnswers(runId: string, questions: string[]): string[] {
  const saved = readAnswers(runId);
  return questions.map((question) => {
    const answer = saved[question];
    return typeof answer === 'string' ? answer : '';
  });
}

export function saveAnswers(
  runId: string,
  questions: string[],
  answers: string[],
): void {
  const payload: Record<string, string> = {};
  questions.forEach((question, index) => {
    const answer = answers[index];
    if (typeof answer === 'string' && answer.trim() !== '') {
      payload[question] = answer;
    }
  });
  if (Object.keys(payload).length === 0) {
    clearRunDraft(runId, ANSWERS_FIELD);
  } else {
    setRunDraft(runId, ANSWERS_FIELD, JSON.stringify(payload));
  }
}

export function clearAnswers(runId: string): void {
  clearRunDraft(runId, ANSWERS_FIELD);
}

export function commentWithAnswers(
  comment: string,
  questions: string[],
  answers: string[],
): string {
  const text = comment.trim();
  const rows: string[] = [];
  questions.forEach((question, index) => {
    const answer = (answers[index] ?? '').trim();
    if (answer === '') return;
    const [first, ...rest] = answer.split(/\r?\n/);
    rows.push(
      [
        `- Duda: ${oneLine(question)}`,
        `  Respuesta: ${first}`,
        ...rest.map((line) => `  ${line}`),
      ].join('\n'),
    );
  });
  if (rows.length === 0) return text;
  const block = `Respuestas a tus dudas:\n${rows.join('\n')}`;
  return text === '' ? block : `${text}\n\n${block}`;
}
