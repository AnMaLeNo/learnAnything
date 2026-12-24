/** Assemble des classes CSS en laissant ce qui est faux. */
export const cx = (...parts: (string | false | null | undefined)[]): string => parts.filter(Boolean).join(" ");
