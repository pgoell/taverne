import { cn } from "./cn.ts";

/** The translucent surface floating panels and desktop chrome sit on over the blurred scene. */
export const glass = cn("rounded-xl border border-border bg-glass");

/** Full-bleed translucent page surface on mobile, framed glass panel on desktop. */
export const pageSurface = cn("bg-glass md:rounded-xl md:border md:border-border");
