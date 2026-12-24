export type InlineNode =
  | { type: 'text'; text: string }
  | { type: 'code'; text: string }
  | { type: 'strong'; children: InlineNode[] };

export type ListItem = {
  inline: InlineNode[];
  checked: boolean | null;
  sublist: { ordered: boolean; items: ListItem[] } | null;
};

export type Block =
  | { type: 'heading'; level: 1 | 2 | 3 | 4; inline: InlineNode[] }
  | { type: 'paragraph'; inline: InlineNode[] }
  | { type: 'code'; text: string }
  | { type: 'list'; ordered: boolean; start: number; items: ListItem[] }
  | { type: 'table'; head: InlineNode[][]; rows: InlineNode[][][] };

export function parseInline(input: string): InlineNode[] {
  const nodes: InlineNode[] = [];
  let text = '';
  let i = 0;

  function flush() {
    if (text !== '') {
      nodes.push({ type: 'text', text });
      text = '';
    }
  }

  while (i < input.length) {
    const char = input[i];
    if (char === '<') {
      const tag = /^<\/?[A-Za-z][^>]*>/.exec(input.slice(i));
      if (tag) {
        text += tag[0];
        i += tag[0].length;
        continue;
      }
    }
    if (char === '`') {
      // Un código abierto con n comillas invertidas se cierra con otras n.
      const fence = /^`+/.exec(input.slice(i))![0];
      let end = i + fence.length;
      for (;;) {
        end = input.indexOf(fence, end);
        if (end === -1) break;
        let after = end + fence.length;
        if (input[after] !== '`') break;
        while (input[after] === '`') after += 1;
        end = after;
      }
      if (end !== -1) {
        flush();
        const code = input.slice(i + fence.length, end);
        nodes.push({ type: 'code', text: fence.length > 1 ? code.trim() : code });
        i = end + fence.length;
      } else {
        text += fence;
        i += fence.length;
      }
      continue;
    } else if (char === '*' && input[i + 1] === '*') {
      const end = input.indexOf('**', i + 2);
      if (end !== -1) {
        flush();
        nodes.push({
          type: 'strong',
          children: parseInline(input.slice(i + 2, end)),
        });
        i = end + 2;
        continue;
      }
    } else if (char === '[') {
      const labelEnd = input.indexOf('](', i + 1);
      if (labelEnd !== -1) {
        const urlEnd = input.indexOf(')', labelEnd + 2);
        if (urlEnd !== -1) {
          flush();
          const label = input.slice(i + 1, labelEnd);
          const url = input.slice(labelEnd + 2, urlEnd);
          nodes.push(...parseInline(label));
          nodes.push({ type: 'text', text: ` (${url})` });
          i = urlEnd + 1;
          continue;
        }
      }
    }
    text += char;
    i += 1;
  }

  flush();
  return nodes;
}

type ListMatch = {
  indent: number;
  ordered: boolean;
  number: number;
  content: string;
};

function matchListItem(line: string): ListMatch | null {
  const match = /^(\s*)([-*]|\d+\.)\s+(.*)$/.exec(line);
  if (!match) return null;
  return {
    indent: match[1].replace(/\t/g, '    ').length,
    ordered: /^\d+\.$/.test(match[2]),
    number: Number.parseInt(match[2], 10) || 1,
    content: match[3],
  };
}

function makeListItem(content: string): ListItem {
  const checkbox = /^\[([ xX])\](?:\s+([\s\S]*))?$/.exec(content);
  if (checkbox) {
    return {
      inline: parseInline(checkbox[2] ?? ''),
      checked: checkbox[1].toLowerCase() === 'x',
      sublist: null,
    };
  }
  return {
    inline: parseInline(content),
    checked: null,
    sublist: null,
  };
}

function parseList(
  lines: string[],
  start: number,
): { block: Extract<Block, { type: 'list' }>; next: number } {
  const first = matchListItem(lines[start])!;
  // El texto se junta antes de interpretarlo: una línea con sangría continúa el punto anterior.
  type Raw = { content: string; sublist: { ordered: boolean; items: string[] } | null };
  const raw: Raw[] = [];
  let i = start;

  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === '') {
      // Una línea en blanco no corta la lista si después sigue otro punto igual.
      let after = i + 1;
      while (after < lines.length && lines[after].trim() === '') after += 1;
      const next = after < lines.length ? matchListItem(lines[after]) : null;
      if (!next) break;
      if (next.indent <= first.indent && next.ordered !== first.ordered) break;
      i = after;
      continue;
    }
    const parent = raw[raw.length - 1];
    const item = matchListItem(line);
    if (!item) {
      if (!parent || !/^\s/.test(line) || isFenceOpening(line.trim())) break;
      const nested = parent.sublist?.items;
      if (nested) nested[nested.length - 1] += `\n${line.trim()}`;
      else parent.content += `\n${line.trim()}`;
      i += 1;
      continue;
    }
    if (item.indent > first.indent && parent) {
      parent.sublist ??= { ordered: item.ordered, items: [] };
      parent.sublist.items.push(item.content);
    } else if (item.ordered !== first.ordered) {
      break;
    } else {
      raw.push({ content: item.content, sublist: null });
    }
    i += 1;
  }

  const items = raw.map(({ content, sublist }) => ({
    ...makeListItem(content),
    sublist: sublist && {
      ordered: sublist.ordered,
      items: sublist.items.map(makeListItem),
    },
  }));
  return {
    block: { type: 'list', ordered: first.ordered, start: first.number, items },
    next: i,
  };
}

function isTableSeparator(line: string): boolean {
  if (!line.includes('|')) return false;
  const cells = splitTableRow(line);
  if (cells.length === 0) return false;
  return cells.every((cell) => /^:?-+:?$/.test(cell));
}

function isFenceOpening(line: string): boolean {
  return /^\s*```[^`]*$/.test(line);
}

function splitTableRow(line: string): string[] {
  let value = line.trim();
  if (value.startsWith('|')) value = value.slice(1);
  if (value.endsWith('|')) value = value.slice(0, -1);
  return value.split('|').map((cell) => cell.trim());
}

export function parseMarkdown(source: string): Block[] {
  const normalized = source.replace(/\r\n?/g, '\n');
  const lines = normalized.split('\n');
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === '') {
      i += 1;
      continue;
    }

    if (isFenceOpening(line)) {
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length) {
        if (/^\s*```\s*$/.test(lines[i])) {
          i += 1;
          break;
        }
        codeLines.push(lines[i]);
        i += 1;
      }
      blocks.push({ type: 'code', text: codeLines.join('\n') });
      continue;
    }

    const heading = /^(#{1,4})[ \t]+(.*)$/.exec(line);
    if (heading) {
      blocks.push({
        type: 'heading',
        level: heading[1].length as 1 | 2 | 3 | 4,
        inline: parseInline(heading[2]),
      });
      i += 1;
      continue;
    }

    if (
      line.includes('|') &&
      i + 1 < lines.length &&
      isTableSeparator(lines[i + 1])
    ) {
      const head = splitTableRow(line).map(parseInline);
      i += 2;
      const rows: InlineNode[][][] = [];
      while (
        i < lines.length &&
        lines[i].trim() !== '' &&
        lines[i].includes('|') &&
        !isFenceOpening(lines[i])
      ) {
        rows.push(splitTableRow(lines[i]).map(parseInline));
        i += 1;
      }
      blocks.push({ type: 'table', head, rows });
      continue;
    }

    if (matchListItem(line)) {
      const parsed = parseList(lines, i);
      blocks.push(parsed.block);
      i = parsed.next;
      continue;
    }

    const paragraphLines: string[] = [line];
    i += 1;
    while (i < lines.length) {
      const next = lines[i];
      if (next.trim() === '') break;
      if (isFenceOpening(next)) break;
      if (/^#{1,4}[ \t]+/.test(next)) break;
      if (matchListItem(next)) break;
      if (
        next.includes('|') &&
        i + 1 < lines.length &&
        isTableSeparator(lines[i + 1])
      ) {
        break;
      }
      paragraphLines.push(next);
      i += 1;
    }
    blocks.push({
      type: 'paragraph',
      inline: parseInline(paragraphLines.join('\n')),
    });
  }

  return blocks;
}
