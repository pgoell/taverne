import type { DOMPurify } from "dompurify";

/** https://www.w3.org/TR/css-color-4/#named-colors */
const namedColours = new Set(
  [
    "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue",
    "blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk",
    "crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki",
    "darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen",
    "darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue",
    "dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite",
    "gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki",
    "lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan",
    "lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen",
    "lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen",
    "magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen",
    "mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream",
    "mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid",
    "palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum",
    "powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown",
    "seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen",
    "steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen",
  ]
    .join(" ")
    .split(" "),
);

/**
 * Named colours whose raw luminance is too low to read cleanly on Taverne's
 * dark glass background, lifted towards white while keeping their hue.
 */
const darkNamedColours = new Set([
  "black",
  "blue",
  "brown",
  "darkblue",
  "darkcyan",
  "darkgreen",
  "darkmagenta",
  "darkolivegreen",
  "darkred",
  "darkslateblue",
  "darkslategray",
  "darkslategrey",
  "darkviolet",
  "dimgray",
  "dimgrey",
  "firebrick",
  "forestgreen",
  "green",
  "indigo",
  "maroon",
  "mediumblue",
  "midnightblue",
  "navy",
  "purple",
  "rebeccapurple",
  "saddlebrown",
  "sienna",
  "teal",
]);

const unknown = (node: Node): node is HTMLUnknownElement =>
  Object.prototype.toString.call(node) === "[object HTMLUnknownElement]";

/**
 * The class an author's class `name` becomes, as SillyTavern renames it, so a
 * message cannot pick up the app's own classes. markdown-it's `language-*`
 * stays, for the code it marks.
 */
export const customClass = (name: string) =>
  name.startsWith("language-") ? name : `custom-${name}`;

/**
 * The id, `for` target or radio group `name` an author writes, prefixed by
 * message scope so pure-CSS tabs and toggles work independently per message
 * without colliding with app DOM ids.
 */
export const customId = (name: string, scope: string) => {
  const prefix = scope === "" ? "custom-" : `custom-${scope}-`;
  return name.startsWith(prefix) ? name : `${prefix}${name.replace(/^custom-/, "")}`;
};

const trimEdges = (element: Element) => {
  const first = element.firstChild;
  if (first instanceof Text) first.data = first.data.trimStart();
  const last = element.lastChild;
  if (last instanceof Text) last.data = last.data.trimEnd();
};

const blocks = new Set([
  "DETAILS",
  "SUMMARY",
  "DIV",
  "P",
  "UL",
  "OL",
  "LI",
  "TABLE",
  "PRE",
  "BLOCKQUOTE",
]);
const block = (node: Node | null) => node === null || blocks.has(node.nodeName);

const trimAtBlocks = (text: Text) => {
  if (block(text.previousSibling) || text.previousSibling?.nodeName === "BR")
    text.data = text.data.replace(/^\s*\n/, "");
  if (block(text.nextSibling)) text.data = text.data.replace(/\n\s*$/, "");
};

const breakLines = (element: Element) => {
  const document = element.ownerDocument;
  const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
  const broken: Array<Text> = [];
  while (walker.nextNode()) {
    const text = walker.currentNode as Text;
    if (text.data.includes("\n") && text.parentElement?.closest("pre") === null) broken.push(text);
  }
  for (const text of broken) {
    trimAtBlocks(text);
    const parts = text.data.split("\n");
    text.replaceWith(
      ...parts.flatMap((part, index) => [
        ...(part === "" ? [] : [document.createTextNode(part)]),
        ...(index < parts.length - 1 ? [document.createElement("br")] : []),
      ]),
    );
  }
};

const fragmentUrl = /url\(\s*(['"]?)#([^)'"\s]+)\1\s*\)/gi;

const rewriteFragmentUrls = (value: string, scope: string) =>
  value.replace(
    fragmentUrl,
    (_whole, quote: string, id: string) => `url(${quote}#${customId(id, scope)}${quote})`,
  );

const urlAttributes = new Set(["fill", "stroke", "style"]);

const scopedNonEmpty = (value: string, scope: string) => {
  const trimmed = value.trim();
  return trimmed === "" ? value : customId(trimmed, scope);
};

const rewriteClasses = (value: string) =>
  value
    .split(/[\t\n\f\r ]+/)
    .filter((name) => name !== "")
    .map(customClass)
    .join(" ");

const rewriteAttribute = (node: Element, name: string, value: string, scope: string): string => {
  if (name === "class") return rewriteClasses(value);
  if (name === "id" || name === "for") return scopedNonEmpty(value, scope);
  if (name === "name" && node.nodeName === "INPUT") return scopedNonEmpty(value, scope);
  if (urlAttributes.has(name) && value.includes("#")) return rewriteFragmentUrls(value, scope);
  if (name === "href") {
    const trimmed = value.trim();
    if (trimmed.startsWith("#") && trimmed.length > 1)
      return `#${customId(trimmed.slice(1), scope)}`;
  }
  return value;
};

/**
 * Teaches a sanitizer the tags a model or preset makes up, such as
 * `<internal_states>` or `<salmon>`, renames classes to `custom-<name>`, and
 * scopes `id`, `for`, `<input name>`, fragment `href`, and `url(#id)`
 * references via `scopeOf` so pure-CSS tabs and SVG gradients work per message
 * without colliding with app ids or sibling messages.
 */
export const keepMadeUpTags = (purify: DOMPurify, scopeOf: () => string) => {
  purify.addHook("uponSanitizeElement", (node, data) => {
    if (!unknown(node)) return;
    trimEdges(node);
    breakLines(node);
    data.allowedTags[data.tagName] = true;
  });
  purify.addHook("uponSanitizeAttribute", (node, data) => {
    data.attrValue = rewriteAttribute(node, data.attrName, data.attrValue, scopeOf());
  });
};

/** How a tag's variant, as in `<orange:shout>`, sets its speech apart. */
const voices: ReadonlyArray<readonly [RegExp, string]> = [
  [/^(shout|yell|scream|roar|angry|loud)/, "font-weight: 700"],
  [/^(whisper|murmur|quiet|soft|mutter)/, "font-style: italic; opacity: 0.85"],
  [/^(thought|think|internal|mind)/, "font-style: italic; opacity: 0.88"],
  [/^(radio|phone|text|comms|static)/, "font-family: ui-monospace, monospace; font-size: 0.94em"],
];

const voiceOf = (variant: string | undefined) =>
  voices.find(([pattern]) => variant !== undefined && pattern.test(variant))?.[1];

const readableColour = (colour: string) =>
  darkNamedColours.has(colour) ? `color-mix(in oklab, ${colour} 58%, white)` : colour;

/** Whether `name` (or its base before `:`) is a CSS named colour used for speech tags. */
export const isColourTag = (name: string): boolean => {
  const base = name.split(":")[0]?.toLowerCase() ?? "";
  return namedColours.has(base);
};

/**
 * Colours the text of each made-up tag named after a CSS colour, which presets
 * rely on for dialogue, lifts very dark named colours for contrast on dark
 * glass, and gives variants such as `<orange:shout>` or `<orange:radio>` a
 * matching voice. Runs after `tidyStyles`, so speaker colours stay distinct.
 */
export const colourMadeUpTags = (fragment: DocumentFragment) => {
  for (const element of fragment.querySelectorAll("*")) {
    const [colour = "", variant] = element.localName.split(":");
    if (!unknown(element) || !namedColours.has(colour)) continue;
    const voice = voiceOf(variant);
    const paint = readableColour(colour);
    element.setAttribute(
      "style",
      voice === undefined ? `color: ${paint}` : `color: ${paint}; ${voice}`,
    );
  }
};
