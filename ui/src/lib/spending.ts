import type { CallRecord, Role } from './api';
import { cost, integer } from './format';

export type Spend = {
  known: number | null;
  unknown: number;
};

export type LastRound = {
  draft: Spend | null;
  review: Spend | null;
};

type Calls = readonly CallRecord[] | null | undefined;

function knownCost(call: CallRecord): number | null {
  const value = call.usage?.costUsd;
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

export function spent(calls: Calls): Spend {
  let known: number | null = null;
  let unknown = 0;
  for (const call of calls ?? []) {
    const value = knownCost(call);
    if (value === null) {
      unknown += 1;
    } else {
      known = (known ?? 0) + value;
    }
  }
  return { known, unknown };
}

type Stretch = {
  role: Role;
  calls: CallRecord[];
};

export function lastRound(calls: Calls): LastRound {
  const stretches: Stretch[] = [];
  for (const call of calls ?? []) {
    const last = stretches[stretches.length - 1];
    if (last && last.role === call.role) {
      last.calls.push(call);
    } else {
      stretches.push({ role: call.role, calls: [call] });
    }
  }

  let draft: Spend | null = null;
  let review: Spend | null = null;
  let draftedSinceImplementer = false;
  for (const stretch of stretches) {
    if (stretch.role === 'drafter') {
      draft = spent(stretch.calls);
      draftedSinceImplementer = true;
    } else if (stretch.role === 'implementer') {
      draftedSinceImplementer = false;
    } else if (stretch.role === 'reviewer' && draftedSinceImplementer) {
      review = spent(stretch.calls);
    }
  }
  return { draft, review };
}

function untold(count: number): string {
  const noun = count === 1 ? 'llamada no informa' : 'llamadas no informan';
  return `${integer(count)} ${noun} del coste`;
}

function amount(value: Spend): string | null {
  if (value.known === null) return null;
  const prefix = value.unknown > 0 ? 'al menos ' : '';
  return `${prefix}${cost(value.known)}`;
}

export function spendingText(
  calls: Calls,
  { round = false }: { round?: boolean } = {},
): string[] {
  const total = spent(calls);
  if (total.known === null) return [];
  const texts = [
    total.unknown > 0
      ? `Llevas gastados al menos ${cost(total.known)} en esta petición: ${untold(total.unknown)}.`
      : `Llevas gastados ${cost(total.known)} en esta petición.`,
  ];
  if (round) {
    const { draft, review } = lastRound(calls);
    const draftText = draft ? amount(draft) : null;
    const reviewText = review ? amount(review) : null;
    if (draftText !== null && reviewText !== null) {
      texts.push(
        `La última vez, redactarla costó ${draftText} y revisarla ${reviewText}.`,
      );
    } else if (draftText !== null) {
      texts.push(`La última vez, redactarla costó ${draftText}.`);
    } else if (reviewText !== null) {
      texts.push(`La última vez, revisarla costó ${reviewText}.`);
    }
  }
  return texts;
}
