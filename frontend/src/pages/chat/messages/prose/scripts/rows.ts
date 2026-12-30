import { markdownInline } from "../Prose.ts";

const bullet = /^[ \t]*(?:[-*+•]|\d{1,3}[.)])[ \t]+/;
const stat = /^([^:|]{1,30}):[ \t]*(.+)$/;
const thought = /^(\*\*.+?)[ \t]+[—–]{1,2}[ \t]+(.+)$/;
const labelled = /^\[(?:[A-Z][A-Z ]*:[ \t]*)?([^\]]+)\][ \t]*(.*)$/;

const trendOf = (value: string) =>
  /^[+]\s*[1-9]/.test(value) ? "up" : /^[-−]\s*[1-9]/.test(value) ? "down" : "even";

const chip = (kind: string, inner: string) =>
  `<span class="tracker-chip tracker-${kind}">${inner}</span>`;

/** `**A** ↔ **B** | BOND: +6 | Sparks: 0`: who, then each number as a chip coloured by its sign. */
const statRow = (text: string) => {
  const [head = "", ...rest] = text.split(/[ \t]+\|[ \t]+/);
  const stats = rest.map((part) => stat.exec(part.trim()));
  if (rest.length === 0 || stats.some((found) => found === null)) return undefined;
  const chips = stats.map((found) => {
    const [, key = "", value = ""] = found ?? [];
    return chip(trendOf(value), `${markdownInline(key.trim())} <b>${markdownInline(value)}</b>`);
  });
  return `<div class="tracker-row"><div class="tracker-head">${markdownInline(head)}</div><div class="tracker-chips">${chips.join("")}</div></div>`;
};

/** `**Name** — *what they think*`: the name over the thought, set as a quote. */
const thoughtRow = (text: string) => {
  const found = thought.exec(text);
  if (found === null) return undefined;
  const [, head = "", body = ""] = found;
  return `<div class="tracker-thought"><div class="tracker-head">${markdownInline(head)}</div><div class="tracker-quote">${markdownInline(body)}</div></div>`;
};

interface Detail {
  readonly badges: ReadonlyArray<string>;
  readonly note?: string;
}

/** What each piece after a labelled entry adds: badges, or words to its note. */
const pieces: ReadonlyArray<readonly [RegExp, (inner: string) => Detail]> = [
  [
    /^\(([^)]*)\)/,
    (inner) =>
      inner.includes(":")
        ? {
            badges: inner
              .split(/,[ \t]*(?=[^,:]{1,30}:)/)
              .map((pair) => chip("meta", markdownInline(pair.trim()))),
          }
        : { badges: [], note: inner },
  ],
  [
    /^\[([^\]]+)\]/,
    (inner) => ({
      badges: [chip(/secret|hidden/i.test(inner) ? "secret" : "meta", markdownInline(inner))],
    }),
  ],
  [/^\*\*([^*]+)\*\*/, (inner) => ({ badges: [chip("status", markdownInline(inner))] })],
  [/^[—–-]+()/, () => ({ badges: [] })],
];

const badgesOf = (rest: string) => {
  const badges: Array<string> = [];
  const notes: Array<string> = [];
  let left = rest.trim();
  while (left !== "") {
    const match = pieces
      .map(([pattern, read]) => [pattern.exec(left), read] as const)
      .find(([found]) => found !== null);
    if (match === undefined) {
      notes.push(left);
      break;
    }
    const [found, read] = match;
    const detail = read(found?.[1] ?? "");
    badges.push(...detail.badges);
    if (detail.note !== undefined) notes.push(detail.note);
    left = left.slice(found?.[0].length ?? left.length).trim();
  }
  return { badges, note: notes.join(" ") };
};

/** `[BULLET: Ryan's slip] (weight: 2, age: 1/12) [secret]`: what it is, then its details as badges. */
const labelledRow = (text: string) => {
  const found = labelled.exec(text);
  if (found === null) return undefined;
  const [, title = "", rest = ""] = found;
  const { badges, note } = badgesOf(rest);
  const said = note === "" ? "" : `<div class="tracker-note">${markdownInline(note)}</div>`;
  return `<div class="tracker-item"><div class="tracker-head">${markdownInline(title)}</div>${said}<div class="tracker-chips">${badges.join("")}</div></div>`;
};

const row = (text: string) =>
  statRow(text) ??
  thoughtRow(text) ??
  labelledRow(text) ??
  `<div class="tracker-line">${markdownInline(text)}</div>`;

/**
 * One tracker section's lines as rows the theme can lay out: numbers as
 * chips, thoughts as quotes, a labelled entry with its details as badges, and
 * any other line as written. A line indented under an item continues it.
 */
export const trackerRows = (lines: ReadonlyArray<string>) => {
  const items: Array<string> = [];
  for (const line of lines) {
    if (bullet.test(line) || items.length === 0) items.push(line.replace(bullet, "").trim());
    else items[items.length - 1] = `${items.at(-1)} ${line.trim()}`;
  }
  return `<div class="tracker-rows">${items.map(row).join("")}</div>`;
};

const skipSection =
  "details, table, svg, img, audio, video, a, button, input, select, textarea, .custom-tracker-rows, .prose-meter-track";
const blockTags = new Set(["DIV", "P", "LI", "UL", "OL"]);
const groupedBullets = /^([A-Za-z][A-Za-z0-9 &/'-]{0,24}):[ \t]+(\[.+$)/;
const kvLine = /^([A-Za-z][A-Za-z0-9 &/'-]{0,24}):[ \t]*(.+)$/;
const parenBadge = /^\(([^()]{1,40})\)$/;
const statusParen = /^(?:FIRED|LOCKED|ACTIVE|RESOLVED|TRIGGERED)\b/i;
const statusBracket = /^(?:loaded|armed|fired|locked|active)$/i;
const shortStatValue = /^[+-−]?\d[\d/%.,\s-]{0,14}$/;

const collectLines = (nodes: ReadonlyArray<Node>): Array<string> => {
  const parts: Array<string> = [];
  const walk = (node: Node) => {
    if (node.nodeType === 3) {
      parts.push(node.textContent ?? "");
      return;
    }
    if (node.nodeType !== 1) return;
    const el = node as Element;
    if (el.tagName === "BR") {
      parts.push("\n");
      return;
    }
    const isBlock = blockTags.has(el.tagName);
    if (isBlock) parts.push("\n");
    for (const child of el.childNodes) walk(child);
    if (isBlock) parts.push("\n");
  };
  for (const node of nodes) walk(node);
  return parts
    .join("")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "");
};

const makeEl = (doc: Document, tag: string, className: string, text?: string) => {
  const el = doc.createElement(tag);
  el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
};

const makeChip = (doc: Document, kind: string, label: string, strongValue?: string) => {
  const el = makeEl(doc, "span", `custom-tracker-chip custom-tracker-${kind}`);
  if (strongValue === undefined) {
    el.textContent = label;
  } else {
    el.append(doc.createTextNode(`${label} `));
    const b = doc.createElement("b");
    b.textContent = strongValue;
    el.append(b);
  }
  return el;
};

interface ParsedChip {
  readonly kind: string;
  readonly text: string;
}

const parseParenDetail = (inner: string): { chips: Array<ParsedChip>; note?: string } => {
  if (statusParen.test(inner)) return { chips: [{ kind: "status", text: inner }] };
  if (inner.includes(":")) {
    return {
      chips: inner
        .split(/,[ \t]*(?=[^,:]{1,30}:)/)
        .map((pair) => ({ kind: "meta", text: pair.trim() })),
    };
  }
  return { chips: [], note: inner };
};

const parseBracketDetail = (inner: string): ParsedChip => {
  if (/secret|hidden/i.test(inner)) return { kind: "secret", text: inner };
  if (statusBracket.test(inner)) return { kind: "status", text: inner };
  return { kind: "meta", text: inner };
};

const parseLabelledDetails = (rest: string) => {
  const chips: Array<ParsedChip> = [];
  const notes: Array<string> = [];
  let left = rest.trim();
  while (left !== "") {
    const paren = /^\(([^)]*)\)/.exec(left);
    if (paren !== null) {
      const detail = parseParenDetail((paren[1] ?? "").trim());
      chips.push(...detail.chips);
      if (detail.note) notes.push(detail.note);
      left = left.slice(paren[0].length).trim();
      continue;
    }
    const bracket = /^\[([^\]]+)\]/.exec(left);
    if (bracket !== null) {
      chips.push(parseBracketDetail((bracket[1] ?? "").trim()));
      left = left.slice(bracket[0].length).trim();
      continue;
    }
    const dash = /^[—–-]+/.exec(left);
    if (dash !== null) {
      left = left.slice(dash[0].length).trim();
      continue;
    }
    notes.push(left);
    break;
  }
  return { chips, note: notes.join(" ") };
};

const buildLabelledItem = (doc: Document, text: string) => {
  const found = labelled.exec(text);
  if (found === null) return makeEl(doc, "div", "custom-tracker-line", text);
  const [, title = "", rest = ""] = found;
  const { chips, note } = parseLabelledDetails(rest);
  const item = makeEl(doc, "div", "custom-tracker-item");
  item.append(makeEl(doc, "div", "custom-tracker-head", title.trim()));
  if (note !== "") item.append(makeEl(doc, "div", "custom-tracker-note", note));
  if (chips.length > 0) {
    const rowEl = makeEl(doc, "div", "custom-tracker-chips");
    for (const c of chips) rowEl.append(makeChip(doc, c.kind, c.text));
    item.append(rowEl);
  }
  return item;
};

const buildField = (doc: Document, key: string, value: string) => {
  const field = makeEl(doc, "div", "custom-tracker-field");
  field.append(makeEl(doc, "span", "custom-tracker-key", key));
  const valClass = /^none$/i.test(value.trim())
    ? "custom-tracker-val custom-tracker-muted"
    : "custom-tracker-val";
  field.append(makeEl(doc, "span", valClass, value));
  return field;
};

const parsePipeParts = (parts: ReadonlyArray<string>) => {
  const headBadges: Array<string> = [];
  const fields: Array<{ readonly key: string; readonly value: string }> = [];
  const extras: Array<string> = [];
  for (const part of parts) {
    const trimmed = part.trim();
    const badge = parenBadge.exec(trimmed);
    if (badge?.[1] !== undefined) {
      headBadges.push(badge[1]);
      continue;
    }
    const pair = stat.exec(trimmed);
    if (pair !== null) {
      fields.push({ key: (pair[1] ?? "").trim(), value: (pair[2] ?? "").trim() });
    } else if (trimmed !== "") {
      extras.push(trimmed);
    }
  }
  return { headBadges, fields, extras };
};

const buildRecordHead = (doc: Document, rawHead: string, headBadges: ReadonlyArray<string>) => {
  const headRow = makeEl(doc, "div", "custom-tracker-record-head");
  const headKv = kvLine.exec(rawHead);
  if (headKv !== null) {
    headRow.append(makeEl(doc, "span", "custom-tracker-head", (headKv[1] ?? "").trim()));
    headRow.append(makeEl(doc, "span", "custom-tracker-record-summary", (headKv[2] ?? "").trim()));
  } else {
    headRow.append(makeEl(doc, "span", "custom-tracker-head", rawHead));
  }
  for (const badge of headBadges) headRow.append(makeChip(doc, "meta", badge));
  return headRow;
};

const buildPipeRecord = (doc: Document, line: string) => {
  const [rawHead = "", ...parts] = line.split(/[ \t]+\|[ \t]+/);
  const head = rawHead.trim();
  const { headBadges, fields, extras } = parsePipeParts(parts);
  const simple = extras.length === 0 && headBadges.length === 0;
  if (simple && fields.length > 0 && fields.every((f) => shortStatValue.test(f.value))) {
    const el = makeEl(doc, "div", "custom-tracker-row");
    el.append(makeEl(doc, "div", "custom-tracker-head", head));
    const chipRow = makeEl(doc, "div", "custom-tracker-chips");
    for (const f of fields) chipRow.append(makeChip(doc, trendOf(f.value), f.key, f.value));
    el.append(chipRow);
    return el;
  }
  if (simple && fields.length === 1 && /thoughts?$/i.test(fields[0]?.key ?? "")) {
    const el = makeEl(doc, "div", "custom-tracker-thought");
    el.append(makeEl(doc, "div", "custom-tracker-head", head));
    el.append(makeEl(doc, "div", "custom-tracker-quote", fields[0]?.value ?? ""));
    return el;
  }
  const record = makeEl(doc, "div", "custom-tracker-record");
  record.append(buildRecordHead(doc, head, headBadges));
  if (fields.length > 0 || extras.length > 0) {
    const list = makeEl(doc, "div", "custom-tracker-fields");
    for (const f of fields) list.append(buildField(doc, f.key, f.value));
    for (const extra of extras) list.append(makeEl(doc, "div", "custom-tracker-note", extra));
    record.append(list);
  }
  return record;
};

const buildSectionLine = (doc: Document, raw: string) => {
  const line = raw.replace(bullet, "").trim();
  const grouped = groupedBullets.exec(line);
  if (grouped !== null) {
    const group = makeEl(doc, "div", "custom-tracker-group");
    group.append(makeEl(doc, "div", "custom-tracker-group-label", (grouped[1] ?? "").trim()));
    for (const entry of (grouped[2] ?? "").split(/,[ \t]*(?=\[)/)) {
      group.append(buildLabelledItem(doc, entry.trim()));
    }
    return group;
  }
  if (labelled.test(line)) return buildLabelledItem(doc, line);
  if (line.includes(" | ")) return buildPipeRecord(doc, line);
  const kv = kvLine.exec(line);
  if (kv !== null && !/^https?$/i.test(kv[1] ?? "")) {
    return buildField(doc, (kv[1] ?? "").trim(), (kv[2] ?? "").trim());
  }
  const lineClass = /^none$/i.test(line)
    ? "custom-tracker-line custom-tracker-muted"
    : "custom-tracker-line";
  return makeEl(doc, "div", lineClass, line);
};

/**
 * Formats a leaf `<details>` inside `<internal_states>` into structured
 * tracker rows, fields, chips, and quotes using safe DOM construction.
 */
export const formatInternalStateSection = (details: HTMLDetailsElement) => {
  if (details.querySelector(skipSection) !== null) return;
  const summary = details.querySelector(":scope > summary");
  const bodyNodes = [...details.childNodes].filter((node) => node !== summary);
  const lines = collectLines(bodyNodes);
  if (lines.length === 0) return;
  const doc = details.ownerDocument;
  const rows = makeEl(doc, "div", "custom-tracker-rows");
  for (const line of lines) rows.append(buildSectionLine(doc, line));
  for (const node of bodyNodes) node.remove();
  details.append(rows);
};
