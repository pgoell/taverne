import { cn } from "./cn.ts";

/** The translucent surface floating panels and desktop chrome sit on over the blurred scene. */
export const glass = cn("rounded-xl border border-border bg-glass");

/** Full-bleed translucent page surface on mobile, framed glass panel on desktop. */
export const pageSurface = cn("bg-glass md:rounded-xl md:border md:border-border");

/** Shared full-screen mobile sheet / docked desktop drawer shell for chat side panels. */
export const sideSheet = (dock: string) =>
  cn(
    glass,
    "fixed inset-0 z-30 flex flex-col overflow-hidden max-lg:bg-background max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] max-sm:pb-[env(safe-area-inset-bottom)] sm:inset-2 sm:left-auto lg:static lg:inset-auto lg:shrink-0",
    dock,
  );
