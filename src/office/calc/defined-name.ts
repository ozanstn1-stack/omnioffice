import { parseAddress } from "./formula";

/**
 * Excel's rule for a legal name: it must start with a letter or underscore,
 * may contain letters, digits, dots and underscores, and must not look like a
 * cell reference (otherwise the formula parser reads `A1` as a cell).
 */
export function isValidDefinedName(name: string): boolean {
  if (!/^[A-Za-z_][A-Za-z0-9_.]*$/.test(name)) return false;
  return parseAddress(name) === null;
}
