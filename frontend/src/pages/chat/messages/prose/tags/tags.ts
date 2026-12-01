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

const unknown = (node: Node): node is HTMLUnknownElement =>
  Object.prototype.toString.call(node) === "[object HTMLUnknownElement]";

/**
 * The class an author's class `name` becomes, as SillyTavern renames it, so a
 * message cannot pick up the app's own classes. markdown-it's `language-*`
 * stays, for the code it marks.
 */
export const customClass = (name: string) =>
  name.startsWith("language-") ? name : `custom-${name}`;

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

/**
 * Teaches a sanitizer the tags a model or preset makes up, such as
 * `<internal_states>` or `<salmon>`.
 *
 * SillyTavern drops such a tag and keeps its text, after turning its line
 * breaks into `<br>` (`addDOMPurifyHooks` in its `public/scripts/chats.js`).
 * This keeps the line breaks the same way, less those beside a block such as
 * `<summary>` or after a `<br>`, where they only add an empty line, and keeps
 * the element, so a theme or regex script can style it and
 * [`colourMadeUpTags`] can colour it. Like SillyTavern it renames each class an author writes to `custom-<name>`, so a message cannot
 * pick up the app's own utility classes and cover the page.
 */
export const keepMadeUpTags = (purify: DOMPurify) => {
  purify.addHook("uponSanitizeElement", (node, data) => {
    if (!unknown(node)) return;
    trimEdges(node);
    breakLines(node);
    data.allowedTags[data.tagName] = true;
  });
  purify.addHook("uponSanitizeAttribute", (_node, data) => {
    if (data.attrName === "class") {
      data.attrValue = data.attrValue
        .split(/[\t\n\f\r ]+/)
        .filter((name) => name !== "")
        .map(customClass)
        .join(" ");
    }
  });
};

/** How a tag's variant, as in `<orange:shout>`, sets its speech apart. */
const voices: ReadonlyArray<readonly [RegExp, string]> = [
  [/^(shout|yell|scream|roar|angry|loud)/, "font-weight: 700"],
  [/^(whisper|murmur|quiet|soft|mutter)/, "font-style: italic; opacity: 0.85"],
];

const voiceOf = (variant: string | undefined) =>
  voices.find(([pattern]) => variant !== undefined && pattern.test(variant))?.[1];

/**
 * Colours the text of each made-up tag named after a CSS colour, which presets
 * rely on for dialogue, and gives a variant such as `<orange:shout>` a voice:
 * bold for a shout, italic for a whisper. It runs after the styles are tidied,
 * so the theme keeps the colour a preset gave each speaker.
 */
export const colourMadeUpTags = (fragment: DocumentFragment) => {
  for (const element of fragment.querySelectorAll("*")) {
    const [colour = "", variant] = element.localName.split(":");
    if (!unknown(element) || !namedColours.has(colour)) continue;
    const voice = voiceOf(variant);
    element.setAttribute(
      "style",
      voice === undefined ? `color: ${colour}` : `color: ${colour}; ${voice}`,
    );
  }
};
