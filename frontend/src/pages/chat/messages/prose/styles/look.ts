/** What a colour does where a declaration uses it. */
type Role = "text" | "surface" | "line";

const textProperties = new Set(["color", "-webkit-text-fill-color", "caret-color"]);
const surfaceProperties = new Set(["background-color", "background-image"]);
const lineProperties = new Set([
  "border-top-color",
  "border-right-color",
  "border-bottom-color",
  "border-left-color",
  "outline-color",
  "box-shadow",
  "text-shadow",
  "text-decoration-color",
  "column-rule-color",
]);

const roleOf = (property: string): Role | undefined => {
  if (textProperties.has(property)) return "text";
  if (surfaceProperties.has(property)) return "surface";
  if (lineProperties.has(property)) return "line";
  return undefined;
};

/**
 * The semantic colours and neutral elevation tiers a theme tells apart, read
 * from what the author picked.
 */
type Kind =
  | "blue"
  | "green"
  | "purple"
  | "red"
  | "warm"
  | "deep"
  | "dark"
  | "raised"
  | "mid"
  | "light"
  | "clear";

/** The named colours a reply is likely to use; any other name reads as mid grey. */
const named: Readonly<Record<string, readonly [number, number, number, number]>> = {
  black: [0, 0, 0, 1],
  white: [255, 255, 255, 1],
  gray: [128, 128, 128, 1],
  grey: [128, 128, 128, 1],
  silver: [192, 192, 192, 1],
  red: [255, 0, 0, 1],
  crimson: [220, 20, 60, 1],
  orange: [255, 165, 0, 1],
  gold: [255, 215, 0, 1],
  yellow: [255, 255, 0, 1],
  green: [0, 128, 0, 1],
  lime: [0, 255, 0, 1],
  teal: [0, 128, 128, 1],
  cyan: [0, 255, 255, 1],
  blue: [0, 0, 255, 1],
  navy: [0, 0, 128, 1],
  purple: [128, 0, 128, 1],
  magenta: [255, 0, 255, 1],
  pink: [255, 192, 203, 1],
  hotpink: [255, 105, 180, 1],
  brown: [165, 42, 42, 1],
  transparent: [0, 0, 0, 0],
};

/**
 * A colour, or a URL or string to step over whole, so that a file named
 * `blue-sky.jpg` or a fragment such as `#fff` keeps its name.
 */
const colours = new RegExp(
  `(url\\([^)]*\\)|"(?:[^"\\\\]|\\\\.)*"|'(?:[^'\\\\]|\\\\.)*')|#[0-9a-f]{3,8}\\b|(?:rgba?|hsla?)\\([^)]*\\)|\\b(?:${Object.keys(named).join("|")})\\b`,
  "gi",
);

/** The colours in `value`, outside any URL or string. */
const coloursIn = (value: string) =>
  [...value.matchAll(colours)].filter((match) => match[1] === undefined).map(([colour]) => colour);

const numbers = (text: string) =>
  [...text.matchAll(/-?[\d.]+%?/g)].map(([part]) =>
    part.endsWith("%") ? Number.parseFloat(part) / 100 : Number.parseFloat(part),
  );

const hex = (text: string) => {
  const digits = text.slice(1);
  const pairs =
    digits.length <= 4 ? [...digits].map((digit) => digit + digit) : (digits.match(/../g) ?? []);
  const [r = 0, g = 0, b = 0, a = 255] = pairs.map((pair) => Number.parseInt(pair, 16));
  return [r / 255, g / 255, b / 255, a / 255] as const;
};

const fromHue = (h: number, s: number, l: number) => {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)] as const;
};

/** The colour as red, green, blue and alpha, each from 0 to 1. */
const rgba = (text: string): readonly [number, number, number, number] => {
  const lower = text.toLowerCase();
  if (lower.startsWith("#")) return hex(lower);
  const [first = 0, second = 0, third = 0, alpha = 1] = numbers(lower);
  if (lower.startsWith("rgb")) {
    const channel = (value: number) => (value <= 1 && /%/.test(lower) ? value : value / 255);
    return [channel(first), channel(second), channel(third), alpha];
  }
  if (lower.startsWith("hsl")) return [...fromHue(first, second, third), alpha];
  const [r, g, b, a] = named[lower] ?? [128, 128, 128, 1];
  return [r / 255, g / 255, b / 255, a];
};

const hueKind = (r: number, g: number, b: number): Kind => {
  const max = Math.max(r, g, b);
  const chroma = max - Math.min(r, g, b);
  const hue =
    max === r
      ? (60 * ((g - b) / chroma) + 360) % 360
      : max === g
        ? 60 * ((b - r) / chroma) + 120
        : 60 * ((r - g) / chroma) + 240;
  if (hue < 15 || hue >= 330) return "red";
  if (hue < 70) return "warm";
  if (hue < 165) return "green";
  return hue < 255 ? "blue" : "purple";
};

const neutralKind = (lightness: number): Kind => {
  if (lightness < 0.09) return "deep";
  if (lightness < 0.18) return "dark";
  if (lightness < 0.35) return "raised";
  return lightness > 0.7 ? "light" : "mid";
};

const kindOf = (text: string): Kind => {
  const [r, g, b, a] = rgba(text);
  if (a < 0.05) return "clear";
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const lightness = (max + min) / 2;
  const chroma = max - min;
  const saturation = chroma === 0 ? 0 : chroma / (1 - Math.abs(2 * lightness - 1));
  if (saturation > 0.35 && lightness > 0.3 && lightness < 0.93) return hueKind(r, g, b);
  return neutralKind(lightness);
};

/**
 * Taverne's colour for each kind in each role, as `theme.css` names them.
 * Text mixes in `currentColor`, the colour it would inherit, so a label stays
 * readable on a coloured bubble as well as on glass. Dark neutrals keep three
 * elevation tiers (`deep`, `dark`, `raised`) so phone bezels, screens and
 * bubbles stay visually distinct.
 */
const palette: Readonly<Record<Role, Readonly<Record<Kind, string>>>> = {
  text: {
    blue: "color-mix(in oklab, var(--primary) 75%, currentColor)",
    green: "color-mix(in oklab, var(--positive) 75%, currentColor)",
    purple: "color-mix(in oklab, var(--accent-violet) 75%, currentColor)",
    red: "color-mix(in oklab, var(--destructive) 75%, currentColor)",
    warm: "color-mix(in oklab, var(--dialogue) 75%, currentColor)",
    deep: "inherit",
    dark: "inherit",
    raised: "inherit",
    mid: "color-mix(in oklab, currentColor 65%, transparent)",
    light: "inherit",
    clear: "transparent",
  },
  surface: {
    blue: "var(--primary)",
    green: "var(--positive)",
    purple: "var(--accent-violet)",
    red: "var(--destructive)",
    warm: "var(--dialogue)",
    deep: "oklch(0 0 0 / 48%)",
    dark: "oklch(0 0 0 / 28%)",
    raised: "oklch(1 0 0 / 9%)",
    mid: "var(--muted)",
    light: "oklch(1 0 0 / 13%)",
    clear: "transparent",
  },
  line: {
    blue: "var(--primary)",
    green: "var(--positive)",
    purple: "var(--accent-violet)",
    red: "var(--destructive)",
    warm: "var(--dialogue)",
    deep: "var(--border)",
    dark: "var(--border)",
    raised: "var(--border)",
    mid: "var(--border)",
    light: "var(--border)",
    clear: "transparent",
  },
};

/** The surfaces on which text takes the dark ink the theme puts on its buttons. */
const bold = new Set<Kind>(["blue", "green", "purple", "red", "warm"]);

/** Whether the theme paints `kind` solid in `role`, so that it can keep the author's see-through. */
const solid = (role: Role, kind: Kind) => bold.has(kind) || (role === "surface" && kind === "mid");

/**
 * How solid a colour must be to take the theme's solid colour, and so the
 * theme's ink on it; a fainter one stays as faint, with the author's text.
 */
const opaque = 0.5;

/**
 * The theme's colour for `colour` in `role`, as see-through as the author
 * made it, so a faint blue tint stays a tint and does not become a button.
 */
const paint = (role: Role, colour: string) => {
  const kind = kindOf(colour);
  const alpha = rgba(colour)[3];
  if (alpha >= opaque || !solid(role, kind)) return palette[role][kind];
  return `color-mix(in oklab, ${palette[role][kind]} ${Math.round(alpha * 100)}%, transparent)`;
};

/**
 * Both values at once, picked by the switch `theme.css` sets on the page: the
 * one not chosen is a `var()` that falls back to nothing
 * (https://www.w3.org/TR/css-variables-1/#guaranteed-invalid), so changing
 * the setting restyles every message without rendering any again.
 */
const either = (themed: string, written: string) =>
  `var(--look-theme, ${themed}) var(--look-written, ${written})`;

/**
 * Themes one declaration, and says what kind of surface it paints, if it
 * paints one.
 */
const themeOne = (style: CSSStyleDeclaration, name: string): Kind | undefined => {
  const value = style.getPropertyValue(name);
  const priority = style.getPropertyPriority(name);
  if (value.includes("var(")) return undefined;
  if (name === "font-family") {
    style.setProperty(name, either("inherit", value), priority);
    return undefined;
  }
  const role = roleOf(name);
  if (role === undefined) return undefined;
  const themed = value.replace(colours, (colour, skipped: string | undefined) =>
    skipped === undefined ? paint(role, colour) : colour,
  );
  if (themed !== value) style.setProperty(name, either(themed, value), priority);
  const first = coloursIn(value)[0];
  return role === "surface" && first !== undefined && rgba(first)[3] >= opaque
    ? kindOf(first)
    : undefined;
};

/**
 * Gives one block of declarations Taverne's look next to the author's: every
 * colour becomes the theme's colour for what it does there, fonts follow the
 * app's, and text on a coloured surface takes the theme's ink. Layout, sizes
 * and radii stay as written, so a phone still reads as the phone it drew.
 */
export const theme = (style: CSSStyleDeclaration) => {
  const color = style.getPropertyValue("color");
  const colorPriority = style.getPropertyPriority("color");
  const surfaces = Array.from(style).map((name) => themeOne(style, name));
  if (surfaces.some((kind) => kind !== undefined && bold.has(kind))) {
    style.setProperty(
      "color",
      either("var(--primary-foreground)", color || "inherit"),
      colorPriority,
    );
  }
};
