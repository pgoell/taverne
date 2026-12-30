import { Mount } from "@effect/ui";
import { Effect, Queue, Schema, Stream } from "effect";

/** Marks every node owned by the feedback overlay so the picker skips it. */
export const FEEDBACK_ATTR = "data-t3-feedback-ui";

/** Default local standalone bridge URL used when pairing from a remote deployment. */
export const DEFAULT_REMOTE_BRIDGE_URL = "http://127.0.0.1:4319";

const STORAGE_KEY = "taverne.feedback.v1";
const HASH_PREFIX = "#t3-feedback=";
const MAX_CANDIDATES = 6;
const VIEWPORT_MARGIN = 12;
const POPOVER_GAP = 10;

const INTERESTING_ATTRS = [
  "id",
  "role",
  "aria-label",
  "title",
  "name",
  "type",
  "href",
  "placeholder",
  "alt",
] as const;

const SVG_SHAPES = new Set([
  "path",
  "circle",
  "rect",
  "line",
  "polyline",
  "polygon",
  "ellipse",
  "g",
  "use",
]);

/** Persisted browser settings for enabling feedback mode and reaching a remote bridge. */
export interface FeedbackSettings {
  readonly enabled: boolean;
  readonly bridgeUrl: string;
  readonly token: string;
}

export const ElementRect = Schema.Struct({
  x: Schema.Number,
  y: Schema.Number,
  width: Schema.Number,
  height: Schema.Number,
});
export type ElementRect = typeof ElementRect.Type;

export const ViewportSize = Schema.Struct({
  width: Schema.Number,
  height: Schema.Number,
});
export type ViewportSize = typeof ViewportSize.Type;

export const ElementAttribute = Schema.Struct({
  name: Schema.String,
  value: Schema.String,
});
export type ElementAttribute = typeof ElementAttribute.Type;

export const ElementAncestor = Schema.Struct({
  tag: Schema.String,
  label: Schema.String,
  selector: Schema.String,
});
export type ElementAncestor = typeof ElementAncestor.Type;

export const ElementStyleSummary = Schema.Struct({
  display: Schema.String,
  fontSize: Schema.String,
  padding: Schema.String,
  borderRadius: Schema.String,
  color: Schema.String,
  backgroundColor: Schema.String,
});
export type ElementStyleSummary = typeof ElementStyleSummary.Type;

/** Serializable description of a clicked DOM element sent with user feedback. */
export const TargetSummary = Schema.Struct({
  tag: Schema.String,
  label: Schema.String,
  selector: Schema.String,
  text: Schema.String,
  classes: Schema.String,
  rect: ElementRect,
  styles: ElementStyleSummary,
  attributes: Schema.Array(ElementAttribute),
  ancestors: Schema.Array(ElementAncestor),
  origin: Schema.optional(Schema.String),
  route: Schema.String,
  viewport: ViewportSize,
});
export type TargetSummary = typeof TargetSummary.Type;

/** Events emitted by [`ElementPicker`] while feedback selection mode is active. */
export type PickerEvent =
  | { readonly _tag: "Hovered"; readonly label: string; readonly rect: ElementRect }
  | { readonly _tag: "ClearedHover" }
  | { readonly _tag: "Picked"; readonly candidates: ReadonlyArray<TargetSummary> };

/** Normalizes a bridge base URL, stripping trailing slashes and rejecting non-HTTP schemes. */
export const normalizeBridgeUrl = (raw: string): string => {
  const s = raw.trim();
  if (!s) return "";
  try {
    const u = new URL(s);
    return u.protocol === "http:" || u.protocol === "https:"
      ? `${u.origin}${u.pathname}`.replace(/\/+$/, "")
      : "";
  } catch {
    return "";
  }
};

const LOOPBACK_NAMES = new Set(["127.0.0.1", "localhost", "::1", "[::1]"]);

const isLoopbackHttpUrl = (raw: string): boolean => {
  try {
    const { protocol, hostname } = new URL(raw);
    return protocol === "http:" && LOOPBACK_NAMES.has(hostname);
  } catch {
    return false;
  }
};

/** Decodes a loopback `#t3-feedback=<base64url>` pairing fragment. */
export const parsePairingHash = (
  hash: string,
): { readonly bridgeUrl: string; readonly token: string } | null => {
  if (!hash.startsWith(HASH_PREFIX)) return null;
  const enc = hash.slice(HASH_PREFIX.length).trim();
  if (!enc) return null;
  try {
    const b64 = enc.replace(/-/g, "+").replace(/_/g, "/");
    const data = JSON.parse(atob(b64.padEnd(Math.ceil(b64.length / 4) * 4, "="))) as Record<
      string,
      unknown
    >;
    const bridgeUrl = typeof data.url === "string" ? normalizeBridgeUrl(data.url) : "";
    const token = typeof data.token === "string" ? data.token.trim() : "";
    return bridgeUrl && isLoopbackHttpUrl(bridgeUrl) && token ? { bridgeUrl, token } : null;
  } catch {
    return null;
  }
};

/** Reads saved feedback settings from `localStorage`. */
export const loadFeedbackSettings = (isDev = import.meta.env.DEV): FeedbackSettings => {
  const fallback: FeedbackSettings = {
    enabled: isDev,
    bridgeUrl: isDev ? "" : DEFAULT_REMOTE_BRIDGE_URL,
    token: "",
  };
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === null) return fallback;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    return {
      enabled: typeof parsed.enabled === "boolean" ? parsed.enabled : fallback.enabled,
      bridgeUrl:
        typeof parsed.bridgeUrl === "string"
          ? normalizeBridgeUrl(parsed.bridgeUrl)
          : fallback.bridgeUrl,
      token: typeof parsed.token === "string" ? parsed.token.trim() : "",
    };
  } catch {
    return fallback;
  }
};

/** Persists feedback settings to `localStorage`. */
export const saveFeedbackSettings = (settings: FeedbackSettings): void => {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        enabled: settings.enabled,
        bridgeUrl: normalizeBridgeUrl(settings.bridgeUrl),
        token: settings.token.trim(),
      }),
    );
  } catch {
    return;
  }
};

/** Consumes a `#t3-feedback=...` pairing fragment and reports whether the overlay should mount. */
export const bootstrapFeedbackMode = (isDev = import.meta.env.DEV): boolean => {
  if (typeof window === "undefined") return isDev;
  const paired = parsePairingHash(window.location.hash);
  if (paired !== null) {
    saveFeedbackSettings({ enabled: true, bridgeUrl: paired.bridgeUrl, token: paired.token });
    window.history.replaceState(
      window.history.state,
      "",
      `${window.location.pathname}${window.location.search}`,
    );
    return true;
  }
  return isDev || loadFeedbackSettings(isDev).enabled;
};

/** Matches Alt+Shift+F / Option+Shift+F across keyboard layouts. */
export const isFeedbackToggleShortcut = (event: {
  readonly key: string;
  readonly code?: string;
  readonly alt: boolean;
  readonly shift: boolean;
  readonly ctrl: boolean;
  readonly meta: boolean;
  readonly defaultPrevented?: boolean;
}): boolean =>
  event.defaultPrevented !== true &&
  event.alt &&
  event.shift &&
  !event.ctrl &&
  !event.meta &&
  (event.code === "KeyF" || (!event.code && event.key.toLowerCase() === "f"));

/** Builds the bridge endpoint URL and optional Bearer header for a request path. */
export const bridgeEndpoint = (
  bridgeUrl: string,
  token: string,
  path: "/__t3_feedback" | "/__t3_feedback/status",
): { readonly url: string; readonly headers: Record<string, string> } => {
  const headers: Record<string, string> = { Accept: "application/json" };
  if (token.trim() !== "") headers.Authorization = `Bearer ${token.trim()}`;
  return { url: `${normalizeBridgeUrl(bridgeUrl)}${path}`, headers };
};

const collapse = (raw: string, limit: number): string => {
  const clean = raw.replace(/\s+/g, " ").trim();
  return clean.length <= limit ? clean : `${clean.slice(0, limit - 1)}…`;
};

const classListOf = (el: Element): ReadonlyArray<string> =>
  (el.getAttribute("class") ?? "").trim().split(/\s+/).filter(Boolean);

const shortSelectorPart = (el: Element): string => {
  const tag = el.tagName.toLowerCase();
  const id = el.getAttribute("id");
  if (id !== null && id !== "" && /^[A-Za-z0-9_-]+$/.test(id)) return `${tag}#${id}`;
  const aria = el.getAttribute("aria-label")?.trim();
  if (aria) return `${tag}[aria-label="${aria.replace(/"/g, '\\"').slice(0, 40)}"]`;
  const role = el.getAttribute("role")?.trim();
  if (role) return `${tag}[role="${role}"]`;
  const classes = classListOf(el)
    .filter((name) => /^[a-z][a-z0-9-]{0,24}$/.test(name))
    .slice(0, 2);
  return classes.length > 0 ? `${tag}.${classes.join(".")}` : tag;
};

const selectorPathOf = (el: Element): string => {
  const parts: Array<string> = [];
  for (let cur: Element | null = el; cur !== null && parts.length < 5; cur = cur.parentElement) {
    const tag = cur.tagName.toLowerCase();
    if (tag === "html" || tag === "body") break;
    parts.unshift(shortSelectorPart(cur));
    if (cur.getAttribute("id")) break;
  }
  return parts.join(" > ");
};

const labelOf = (el: Element): string => {
  const tag = el.tagName.toLowerCase();
  for (const attr of ["aria-label", "title", "alt"] as const) {
    const value = el.getAttribute(attr)?.trim();
    if (value) return `<${tag}> "${collapse(value, 40)}"`;
  }
  const text = collapse(el.textContent ?? "", 36);
  if (text !== "") return `<${tag}> "${text}"`;
  const id = el.getAttribute("id")?.trim();
  return id ? `<${tag}#${id}>` : `<${tag}>`;
};

const attributesOf = (el: Element): ReadonlyArray<ElementAttribute> => {
  const out: Array<ElementAttribute> = [];
  for (const name of INTERESTING_ATTRS) {
    const value = el.getAttribute(name);
    if (value && value.trim() !== "") out.push({ name, value: collapse(value, 120) });
  }
  for (const attr of Array.from(el.attributes)) {
    if (!attr.name.startsWith("data-") || attr.name === FEEDBACK_ATTR || !attr.value.trim()) {
      continue;
    }
    out.push({ name: attr.name, value: collapse(attr.value, 120) });
    if (out.length >= 14) break;
  }
  return out;
};

const rectOf = (el: Element): ElementRect => {
  const box = el.getBoundingClientRect();
  return {
    x: Math.round(box.left),
    y: Math.round(box.top),
    width: Math.round(box.width),
    height: Math.round(box.height),
  };
};

const stylesOf = (el: Element): ElementStyleSummary => {
  const c = el.ownerDocument.defaultView?.getComputedStyle(el);
  return {
    display: c?.display ?? "",
    fontSize: c?.fontSize ?? "",
    padding: c?.padding ?? "",
    borderRadius: c?.borderRadius ?? "",
    color: c?.color ?? "",
    backgroundColor: c?.backgroundColor ?? "",
  };
};

const ancestorsOf = (el: Element): ReadonlyArray<ElementAncestor> => {
  const out: Array<ElementAncestor> = [];
  for (
    let cur = el.parentElement;
    cur !== null && out.length < MAX_CANDIDATES;
    cur = cur.parentElement
  ) {
    const tag = cur.tagName.toLowerCase();
    if (tag === "html" || tag === "body") break;
    out.push({ tag, label: labelOf(cur), selector: shortSelectorPart(cur) });
  }
  return out;
};

/** Returns true when `target` is inside the feedback overlay's own DOM subtree. */
export const isFeedbackNode = (target: EventTarget | null): boolean => {
  if (target === null || typeof target !== "object") return false;
  if ("closest" in target && typeof target.closest === "function") {
    return target.closest(`[${FEEDBACK_ATTR}]`) !== null;
  }
  if ("parentElement" in target && target.parentElement instanceof Element) {
    return target.parentElement.closest(`[${FEEDBACK_ATTR}]`) !== null;
  }
  return false;
};

/** Lifts decorative SVG shapes up to their owning icon or interactive parent. */
export const meaningfulTarget = (el: Element): Element => {
  let cur = el;
  while (SVG_SHAPES.has(cur.tagName.toLowerCase()) && cur.parentElement !== null) {
    cur = cur.parentElement;
  }
  if (
    cur.tagName.toLowerCase() === "svg" &&
    cur.getAttribute("aria-hidden") === "true" &&
    cur.parentElement !== null
  ) {
    const parentTag = cur.parentElement.tagName.toLowerCase();
    if (parentTag === "button" || parentTag === "a" || parentTag === "label") {
      return cur.parentElement;
    }
  }
  return cur;
};

/** Finds the deepest non-feedback page element at viewport coordinates `(x, y)`. */
export const elementAtPoint = (doc: Document, x: number, y: number): Element | null => {
  if (typeof doc.elementsFromPoint !== "function") return null;
  for (const el of doc.elementsFromPoint(x, y)) {
    const tag = el.tagName.toLowerCase();
    if (tag === "html" || tag === "body" || isFeedbackNode(el)) continue;
    return meaningfulTarget(el);
  }
  return null;
};

/** Builds a serializable summary of a DOM element for display and agent prompts. */
export const describeElement = (el: Element): TargetSummary => {
  const win = el.ownerDocument.defaultView;
  const origin = win?.location.origin;
  const route =
    win === null ? "/" : `${win.location.pathname}${win.location.search}${win.location.hash}`;
  const viewport =
    win === null ? { width: 0, height: 0 } : { width: win.innerWidth, height: win.innerHeight };
  return {
    tag: el.tagName.toLowerCase(),
    label: labelOf(el),
    selector: selectorPathOf(el),
    text: collapse(el.textContent ?? "", 200),
    classes: collapse(classListOf(el).join(" "), 240),
    rect: rectOf(el),
    styles: stylesOf(el),
    attributes: attributesOf(el),
    ancestors: ancestorsOf(el),
    ...(origin === undefined || origin === "null" ? {} : { origin }),
    route,
    viewport,
  };
};

/** Collects the clicked element plus up to five enclosing ancestors as selectable targets. */
export const collectCandidates = (el: Element): ReadonlyArray<TargetSummary> => {
  const out: Array<TargetSummary> = [];
  for (
    let cur: Element | null = meaningfulTarget(el);
    cur !== null && out.length < MAX_CANDIDATES;
    cur = cur.parentElement
  ) {
    const tag = cur.tagName.toLowerCase();
    if (tag === "html" || tag === "body") break;
    out.push(describeElement(cur));
  }
  return out;
};

/** Computes clamped fixed viewport coordinates for the feedback popover next to `rect`. */
export const popoverPosition = (
  rect: ElementRect,
  viewport: ViewportSize,
  popover: ViewportSize,
): { readonly left: number; readonly top: number } => {
  const maxLeft = Math.max(VIEWPORT_MARGIN, viewport.width - popover.width - VIEWPORT_MARGIN);
  const maxTop = Math.max(VIEWPORT_MARGIN, viewport.height - popover.height - VIEWPORT_MARGIN);
  const preferredLeft = rect.x + Math.min(rect.width / 2, popover.width / 2) - popover.width / 2;
  const left = Math.round(Math.min(maxLeft, Math.max(VIEWPORT_MARGIN, preferredLeft)));

  const below = rect.y + rect.height + POPOVER_GAP;
  if (below + popover.height + VIEWPORT_MARGIN <= viewport.height) {
    return { left, top: Math.round(Math.max(VIEWPORT_MARGIN, below)) };
  }
  const above = rect.y - popover.height - POPOVER_GAP;
  if (above >= VIEWPORT_MARGIN) return { left, top: Math.round(above) };
  return { left, top: Math.round(Math.min(maxTop, Math.max(VIEWPORT_MARGIN, rect.y))) };
};

const isLoopbackOrigin = (origin: string | undefined): boolean =>
  origin === undefined || isLoopbackHttpUrl(origin);

const formatDetails = (t: TargetSummary): ReadonlyArray<string> => {
  const lines: Array<string> = [
    ...(t.origin ? [`- Origin: ${t.origin}`] : []),
    `- Route: ${t.route}`,
    `- Viewport: ${t.viewport.width}x${t.viewport.height}`,
    `- Element: ${t.label}`,
    `- Selector: ${t.selector}`,
    `- Box: x=${t.rect.x}, y=${t.rect.y}, w=${t.rect.width}, h=${t.rect.height}`,
  ];
  if (t.text) lines.push(`- Text: ${JSON.stringify(t.text)}`);
  if (t.classes) lines.push(`- Classes: ${t.classes}`);
  if (t.attributes.length > 0) {
    lines.push(
      `- Attributes: ${t.attributes.map((a) => `${a.name}=${JSON.stringify(a.value)}`).join(", ")}`,
    );
  }
  const styles = [
    t.styles.display && `display=${t.styles.display}`,
    t.styles.fontSize && `font=${t.styles.fontSize}`,
    t.styles.padding && `padding=${t.styles.padding}`,
    t.styles.borderRadius && `radius=${t.styles.borderRadius}`,
  ].filter(Boolean);
  if (styles.length > 0) lines.push(`- Styles: ${styles.join(", ")}`);
  if (t.ancestors.length > 0) {
    lines.push("- Ancestors:");
    for (const [i, a] of t.ancestors.entries())
      lines.push(`  ${i + 1}. ${a.label} (${a.selector})`);
  }
  return lines;
};

/** Formats user feedback and target metadata into a prompt for a T3 Code session. */
export const formatFeedbackPrompt = (feedback: string, target: TargetSummary): string => {
  const closing = isLoopbackOrigin(target.origin)
    ? "Please make the requested change in the frontend codebase directly (Vite HMR updates the page live)."
    : `Reported from live deployment (${target.origin}). Please make the requested change in the frontend codebase directly; it will appear there after commit and deploy.`;
  return [
    "[Frontend UI Feedback]",
    "",
    "User feedback:",
    feedback.trim(),
    "",
    "Selected element:",
    ...formatDetails(target),
    "",
    closing,
  ].join("\n");
};

const sameRect = (a: ElementRect | null, b: ElementRect): boolean =>
  a !== null && a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

const bindElementPicker = (doc: Document, emit: (event: PickerEvent) => void): (() => void) => {
  const win = doc.defaultView;
  let hovered: Element | null = null;
  let lastRect: ElementRect | null = null;
  let pending: { x: number; y: number } | null = null;
  let rafId = 0;

  const prevCursor = doc.documentElement.style.cursor;
  doc.documentElement.style.cursor = "crosshair";

  const reportHover = (el: Element | null) => {
    if (el === null) {
      if (hovered !== null) {
        hovered = null;
        lastRect = null;
        emit({ _tag: "ClearedHover" });
      }
      return;
    }
    const nextRect = rectOf(el);
    if (el === hovered && sameRect(lastRect, nextRect)) return;
    hovered = el;
    lastRect = nextRect;
    emit({ _tag: "Hovered", label: labelOf(el), rect: nextRect });
  };

  const flushHover = () => {
    rafId = 0;
    if (pending === null) return;
    const { x, y } = pending;
    pending = null;
    reportHover(elementAtPoint(doc, x, y));
  };

  const onMove = (e: PointerEvent) => {
    if (isFeedbackNode(e.target)) {
      pending = null;
      reportHover(null);
      return;
    }
    pending = { x: e.clientX, y: e.clientY };
    if (rafId === 0 && win !== null) rafId = win.requestAnimationFrame(flushHover);
  };

  const onDown = (e: PointerEvent) => {
    if (isFeedbackNode(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
  };

  const onClick = (e: MouseEvent) => {
    if (isFeedbackNode(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    const target = elementAtPoint(doc, e.clientX, e.clientY);
    if (target === null) return;
    const candidates = collectCandidates(target);
    if (candidates.length > 0) emit({ _tag: "Picked", candidates });
  };

  const onChange = () => {
    if (hovered !== null) reportHover(hovered.isConnected ? hovered : null);
  };

  doc.addEventListener("pointermove", onMove, true);
  doc.addEventListener("pointerdown", onDown, true);
  doc.addEventListener("click", onClick, true);
  doc.addEventListener("scroll", onChange, true);
  win?.addEventListener("resize", onChange);

  return () => {
    if (rafId !== 0 && win !== null) win.cancelAnimationFrame(rafId);
    doc.documentElement.style.cursor = prevCursor;
    doc.removeEventListener("pointermove", onMove, true);
    doc.removeEventListener("pointerdown", onDown, true);
    doc.removeEventListener("click", onClick, true);
    doc.removeEventListener("scroll", onChange, true);
    win?.removeEventListener("resize", onChange);
  };
};

/** Captures hover highlights and intercepts clicks across the document while picking. */
export const ElementPicker = Mount.makeStream("ElementPicker", {}, (node: HTMLElement) =>
  Stream.callback<PickerEvent>((queue) =>
    Effect.acquireRelease(
      Effect.sync(() =>
        bindElementPicker(node.ownerDocument, (event) => {
          Queue.offerUnsafe(queue, event);
        }),
      ),
      (cleanup) => Effect.sync(cleanup),
    ),
  ),
);
