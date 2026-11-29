import { type ClassValue, clsx } from "clsx";
import { twMerge } from "tailwind-merge";

/**
 * One class string from Tailwind tokens, later ones winning a conflict.
 * Every class string goes through it so `@shadcn/lint` sees the classes.
 */
export const cn = (...inputs: ReadonlyArray<ClassValue>): string => twMerge(clsx(inputs));
