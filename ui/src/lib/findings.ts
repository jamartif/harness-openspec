import type { Finding, FindingRef, Review } from './api';
import { clearRunDraft, getRunDraft, setRunDraft } from './drafts';

export type FindingsTarget = 'spec' | 'code';

export type FindingVariant = {
  reviewer: string;
  blocking: boolean;
  quote: string;
  problem: string;
  suggestion: string;
};

export type GroupedFinding = Finding & {
  reviewers?: string[];
  variants?: FindingVariant[];
};

const field = (target: FindingsTarget) => `findings:${target}`;

export const FINDING_SOURCE_KEY = '__reviewFindingSource';

type KeyedFinding = Finding & { [FINDING_SOURCE_KEY]?: string };

export function findingKey(finding: Finding): string {
  const source = (finding as KeyedFinding)[FINDING_SOURCE_KEY];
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

/** Une nombres en español: «A», «A y B», «A, B y C». */
export function joinReviewers(names: string[]): string {
  if (names.length === 0) return '';
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} y ${names[1]}`;
  return `${names.slice(0, -1).join(', ')} y ${names[names.length - 1]}`;
}

const ACCENTS: Record<string, string> = {
  á: 'a',
  à: 'a',
  ä: 'a',
  â: 'a',
  é: 'e',
  è: 'e',
  ë: 'e',
  ê: 'e',
  í: 'i',
  ì: 'i',
  ï: 'i',
  î: 'i',
  ó: 'o',
  ò: 'o',
  ö: 'o',
  ô: 'o',
  ú: 'u',
  ù: 'u',
  ü: 'u',
  û: 'u',
};

const WITHOUT_ACCENTS = /[áàäâéèëêíìïîóòöôúùüû]/g;

function normalizeText(text: string): string {
  return text
    .toLowerCase()
    .replace(WITHOUT_ACCENTS, (char) => ACCENTS[char] ?? char);
}

function tokens(text: string): string[] {
  const normalized = normalizeText(text)
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
  return normalized === '' ? [] : normalized.split(/\s+/);
}

const QUOTE_PREFIXES = [
  'when ',
  'then ',
  'and ',
  'given ',
  'requirement ',
];

export function normQuote(text: string): string {
  let quote = tokens(text).join(' ');
  let stripped = true;
  while (stripped) {
    stripped = false;
    for (const prefix of QUOTE_PREFIXES) {
      if (quote.startsWith(prefix)) {
        quote = quote.slice(prefix.length);
        stripped = true;
      }
    }
  }
  return quote;
}

const STOP_WORDS = new Set([
  'para',
  'como',
  'esta',
  'este',
  'esto',
  'estos',
  'estas',
  'pero',
  'porque',
  'cuando',
  'donde',
  'sobre',
  'entre',
  'desde',
  'hasta',
  'tiene',
  'tienen',
  'puede',
  'pueden',
  'debe',
  'deben',
  'dice',
  'dicen',
  'queda',
  'quedan',
  'falta',
  'faltan',
  'define',
  'definen',
  'definir',
  'fija',
  'fijan',
  'fijar',
  'indica',
  'indican',
  'especifica',
  'especificacion',
  'propuesta',
  'cambio',
  'tarea',
  'tareas',
  'archivo',
  'archivos',
  'codigo',
  'funcion',
  'funciones',
  'caso',
  'casos',
  'valor',
  'valores',
  'ningun',
  'ninguna',
  'ninguno',
  'algun',
  'alguna',
  'alguno',
  'solo',
  'tambien',
  'mismo',
  'misma',
  'otro',
  'otra',
  'otros',
  'otras',
  'cada',
  'todo',
  'toda',
  'todos',
  'todas',
  'hace',
  'hacer',
  'sera',
  'sean',
  'sino',
  'aqui',
  'alli',
  'tres',
  'dos',
  'uno',
  'una',
  'unos',
  'unas',
  'los',
  'las',
  'del',
  'por',
  'con',
  'sin',
  'que',
  'hay',
  'mas',
  'muy',
  'bien',
  'mal',
  'asi',
  'shall',
  'must',
  'when',
  'then',
  'and',
]);

const DIGIT = /\p{N}/u;

export function keywords(text: string): Set<string> {
  const result = new Set<string>();
  for (const word of tokens(text)) {
    const hasDigit = DIGIT.test(word);
    const longEnough = [...word].length >= 3;
    if ((hasDigit || longEnough) && !STOP_WORDS.has(word)) {
      result.add(word);
    }
  }
  return result;
}

function charCount(text: string): number {
  return [...text].length;
}

function intersectionSize(a: Set<string>, b: Set<string>): number {
  let shared = 0;
  for (const item of a) {
    if (b.has(item)) shared += 1;
  }
  return shared;
}

function unionSize(a: Set<string>, b: Set<string>): number {
  let size = a.size;
  for (const item of b) {
    if (!a.has(item)) size += 1;
  }
  return size;
}

export function sameFinding(a: Finding, b: Finding): boolean {
  const qa = normQuote(a.quote);
  const qb = normQuote(b.quote);
  const pa = keywords(a.problem);
  const pb = keywords(b.problem);
  const sharedP = intersectionSize(pa, pb);

  const sameQuote =
    (qa !== '' && qa === qb) ||
    (Math.min(charCount(qa), charCount(qb)) >= 16 &&
      (qa.includes(qb) || qb.includes(qa)));
  if (sameQuote && (sharedP >= 1 || pa.size === 0 || pb.size === 0)) {
    return true;
  }

  if (sharedP >= 2) {
    const qaWords = keywords(a.quote);
    const qbWords = keywords(b.quote);
    if (intersectionSize(qaWords, qbWords) < 1) return false;
    const total = Math.max(1, unionSize(pa, pb));
    return sharedP * 100 >= 40 * total;
  }

  return false;
}

export type SourcedFinding = {
  sourceId: string;
  reviewer: string;
  finding: Finding;
};

type GroupMember = SourcedFinding;

export function findingRefs(finding: GroupedFinding): FindingRef[] {
  return [
    { quote: finding.quote, problem: finding.problem },
    ...(finding.variants ?? []).map((variant) => ({
      quote: variant.quote,
      problem: variant.problem,
    })),
  ];
}

export function groupFindings(
  entries: SourcedFinding[],
  options: { listSingleReviewer?: boolean } = {},
): GroupedFinding[] {
  const groups: Array<{ members: GroupMember[]; blocking: boolean }> = [];
  for (const entry of entries) {
    const target = groups.find(
      (group) =>
        !group.members.some((member) => member.sourceId === entry.sourceId) &&
        group.members.some((member) =>
          sameFinding(member.finding, entry.finding),
        ),
    );
    if (target) {
      target.members.push(entry);
      target.blocking = target.blocking || entry.finding.blocking;
    } else {
      groups.push({
        members: [entry],
        blocking: entry.finding.blocking,
      });
    }
  }

  const result = groups.map((group): GroupedFinding => {
    const representative = group.blocking
      ? (group.members.find((member) => member.finding.blocking) ??
        group.members[0])
      : group.members[0];
    let suggestion = representative.finding.suggestion;
    if (suggestion.trim() === '') {
      const borrowed = group.members.find(
        (member) => member.finding.suggestion.trim() !== '',
      );
      if (borrowed) suggestion = borrowed.finding.suggestion;
    }
    const output: GroupedFinding = {
      ...representative.finding,
      blocking: group.blocking,
      suggestion,
    };
    if (group.members.length > 1) {
      const sinces = group.members
        .map((member) => member.finding.since)
        .filter((since): since is number => since !== undefined);
      if (sinces.length > 0) {
        output.since = Math.min(...sinces);
      } else {
        delete output.since;
      }
    }
    const source = (representative.finding as KeyedFinding)[FINDING_SOURCE_KEY];
    if (source !== undefined) {
      Object.defineProperty(output, FINDING_SOURCE_KEY, {
        value: source,
        enumerable: false,
      });
    }
    const reviewers: string[] = [];
    for (const member of group.members) {
      if (!reviewers.includes(member.reviewer)) {
        reviewers.push(member.reviewer);
      }
    }
    if (group.members.length > 1 || options.listSingleReviewer) {
      output.reviewers = reviewers;
    }
    if (group.members.length > 1) {
      output.variants = group.members
        .filter((member) => member !== representative)
        .map((member) => ({
          reviewer: member.reviewer,
          blocking: member.finding.blocking,
          quote: member.finding.quote,
          problem: member.finding.problem,
          suggestion: member.finding.suggestion,
        }));
    }
    return output;
  });

  return result
    .map((finding, index) => ({ finding, index }))
    .sort(
      (a, b) =>
        Number(b.finding.blocking) - Number(a.finding.blocking) ||
        a.index - b.index,
    )
    .map((item) => item.finding);
}
