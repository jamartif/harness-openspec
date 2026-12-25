import type { Check } from './api';
import { knownFix } from './checkFix';

export type CommandSuggestion = {
  setup: string[];
  checks: Check[];
};

export type SuggestionTarget = {
  setup: string[];
  checks: Check[];
};

export type MergeSuggestionsResult = {
  setup: string[];
  checks: Check[];
  offered: number;
  added: number;
};

function freeCheckName(name: string, used: Set<string>): string {
  const base = name.trim();
  if (!used.has(base)) return base;
  let suffix = 2;
  while (used.has(`${base} ${suffix}`)) suffix += 1;
  return `${base} ${suffix}`;
}

export function mergeSuggestions(
  current: SuggestionTarget,
  suggestion: CommandSuggestion,
): MergeSuggestionsResult {
  const setup = [...current.setup];
  const checks = current.checks.map((check) => {
    const copy: Check = {
      name: check.name,
      command: check.command,
    };
    if (typeof check.fix === 'string') copy.fix = check.fix;
    return copy;
  });

  const seenSetup = new Set(
    setup.map((command) => command.trim()).filter((command) => command !== ''),
  );
  const seenCommands = new Set(
    checks
      .map((check) => check.command.trim())
      .filter((command) => command !== ''),
  );
  const usedNames = new Set(
    checks.map((check) => check.name.trim()).filter((name) => name !== ''),
  );

  let offered = 0;
  let added = 0;

  for (const command of suggestion.setup) {
    const trimmed = command.trim();
    if (trimmed === '') continue;
    offered += 1;
    if (seenSetup.has(trimmed)) continue;
    setup.push(command);
    seenSetup.add(trimmed);
    added += 1;
  }

  for (const check of suggestion.checks) {
    const command = check.command;
    const trimmedCommand = command.trim();
    if (trimmedCommand === '') continue;
    offered += 1;
    if (seenCommands.has(trimmedCommand)) continue;
    const name = freeCheckName(check.name, usedNames);
    const fix =
      typeof check.fix === 'string' && check.fix.trim() !== ''
        ? check.fix
        : knownFix(command);
    checks.push(fix === null ? { name, command } : { name, command, fix });
    seenCommands.add(trimmedCommand);
    if (name !== '') usedNames.add(name);
    added += 1;
  }

  return { setup, checks, offered, added };
}
