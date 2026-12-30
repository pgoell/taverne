import type { Html } from "@effect/ui/html";
import type { IconNode } from "lucide";
import { cn } from "./cn.ts";

const builders = <M>(h: Html.H<M>) => ({
  circle: h.circle,
  rect: h.rect,
  line: h.line,
  polyline: h.polyline,
  polygon: h.polygon,
  ellipse: h.ellipse,
  path: h.path,
});

const shape = <M>(h: Html.H<M>, [tag, attributes]: IconNode[number]) => {
  const all = builders(h);
  const element = tag in all ? all[tag as keyof typeof all] : all.path;
  let built: ReturnType<typeof h.path.attr> = element as typeof h.path;
  for (const [name, value] of Object.entries(attributes)) {
    if (value !== undefined) built = built.attr(name as "d", String(value));
  }
  return built;
};

/** A Lucide icon, drawn in the current text colour. */
export const Icon = <M>(h: Html.H<M>, icon: IconNode, className?: string, strokeWidth = 1.8) =>
  h.svg
    .class(cn("size-[18px] shrink-0", className))
    .attrs({
      viewBox: "0 0 24 24",
      fill: "none",
      stroke: "currentColor",
      "stroke-width": String(strokeWidth),
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
      "aria-hidden": "true",
    })
    .children(...icon.map((part) => shape(h, part)));
