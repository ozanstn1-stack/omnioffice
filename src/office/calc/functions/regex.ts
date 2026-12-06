/**
 * Excel 365 regex functions: REGEXTEST, REGEXEXTRACT and REGEXREPLACE.
 *
 * Uses JavaScript RegExp with a linear-time structural nested-quantifier guard
 * and length cap so adversarial patterns fail fast with `#VALUE!` instead of
 * stalling formula evaluation.
 */
import { MAX_SPILL_CELLS } from "./arrays";
import { registerFunction } from "../registry";
import { ERR, FormulaError, isError, toNumber, toText, type CellMatrix, type Scalar } from "../scalars";

const MAX_PATTERN_LENGTH = 512;

function scalarText(args: Scalar[][][], index: number): string | FormulaError {
  const raw = args[index]?.[0]?.[0];
  if (isError(raw)) return raw;
  return toText(raw ?? "");
}

function optionalInt(args: Scalar[][][], index: number, fallback: number): number | FormulaError {
  const raw = args[index]?.[0]?.[0];
  if (raw === undefined || raw === "") return fallback;
  if (isError(raw)) return raw;
  const value = toNumber(raw);
  return isError(value) ? value : Math.trunc(value);
}

/** Rejects long patterns or nested quantifiers such as `(a+)+` or `(a*){2,}`. */
export function isSafeRegexPattern(pattern: string): boolean {
  if (pattern.length > MAX_PATTERN_LENGTH) return false;
  const groups: Array<{ hasQuantifier: boolean }> = [];
  let inCharClass = false;
  let lastAtomWasQuantified = false;
  let closedGroupHadQuantifier: boolean | null = null;

  for (let i = 0; i < pattern.length; i += 1) {
    const ch = pattern[i];
    if (ch === "\\") {
      if (i + 1 >= pattern.length) return false;
      i += 1;
      lastAtomWasQuantified = false;
      closedGroupHadQuantifier = null;
      continue;
    }
    if (inCharClass) {
      if (ch === "]") {
        inCharClass = false;
        lastAtomWasQuantified = false;
        closedGroupHadQuantifier = null;
      }
      continue;
    }
    if (ch === "[") {
      inCharClass = true;
      lastAtomWasQuantified = false;
      closedGroupHadQuantifier = null;
      continue;
    }
    if (ch === "(") {
      if (pattern[i + 1] === "?") {
        const next = pattern[i + 2];
        if (next === ":" || next === "=" || next === "!") {
          i += 2;
        } else if (next === "<") {
          const after = pattern[i + 3];
          if (after === "=" || after === "!") {
            i += 3;
          } else {
            const close = pattern.indexOf(">", i + 3);
            if (close < 0) return false;
            i = close;
          }
        }
      }
      groups.push({ hasQuantifier: false });
      lastAtomWasQuantified = false;
      closedGroupHadQuantifier = null;
      continue;
    }
    if (ch === ")") {
      const popped = groups.pop();
      closedGroupHadQuantifier = popped?.hasQuantifier ?? false;
      lastAtomWasQuantified = false;
      continue;
    }
    if (ch === "*" || ch === "+" || ch === "?") {
      if (lastAtomWasQuantified && ch === "?") {
        lastAtomWasQuantified = false;
        continue;
      }
      if (closedGroupHadQuantifier || lastAtomWasQuantified) return false;
      for (const group of groups) group.hasQuantifier = true;
      lastAtomWasQuantified = true;
      closedGroupHadQuantifier = null;
      continue;
    }
    if (ch === "{") {
      const brace = /^\{\d+(?:,\d*)?\}/.exec(pattern.slice(i));
      if (brace) {
        if (closedGroupHadQuantifier || lastAtomWasQuantified) return false;
        for (const group of groups) group.hasQuantifier = true;
        i += brace[0].length - 1;
        lastAtomWasQuantified = true;
        closedGroupHadQuantifier = null;
        continue;
      }
    }
    lastAtomWasQuantified = false;
    closedGroupHadQuantifier = null;
  }
  return !inCharClass;
}

function compileRegex(pattern: string, flags: string): RegExp | FormulaError {
  if (!isSafeRegexPattern(pattern)) return ERR.value();
  try {
    return new RegExp(pattern, flags);
  } catch {
    return ERR.value();
  }
}

function caseFlags(args: Scalar[][][], index: number, global = false): string | FormulaError {
  const mode = optionalInt(args, index, 0);
  if (isError(mode)) return mode;
  if (mode !== 0 && mode !== 1) return ERR.value();
  return `${global ? "g" : ""}${mode === 1 ? "i" : ""}`;
}

interface MatchHit {
  start: number;
  end: number;
  text: string;
}

function collectMatches(text: string, regex: RegExp): MatchHit[] {
  const hits: MatchHit[] = [];
  let match: RegExpExecArray | null;
  while ((match = regex.exec(text)) !== null) {
    hits.push({ start: match.index, end: match.index + match[0].length, text: match[0] });
    if (hits.length >= MAX_SPILL_CELLS) break;
    if (match[0].length === 0) {
      if (regex.lastIndex >= text.length) break;
      regex.lastIndex += 1;
    }
  }
  return hits;
}

registerFunction(
  "REGEXTEST",
  (args) => {
    const text = scalarText(args, 0);
    if (isError(text)) return text;
    const pattern = scalarText(args, 1);
    if (isError(pattern)) return pattern;
    const flags = caseFlags(args, 2);
    if (isError(flags)) return flags;
    const regex = compileRegex(pattern, flags);
    return isError(regex) ? regex : regex.test(text);
  },
  2,
  3,
  false,
  { signature: "REGEXTEST(text, pattern, [case_sensitivity])", category: "Text" },
);

registerFunction(
  "REGEXEXTRACT",
  (args): Scalar | CellMatrix => {
    const text = scalarText(args, 0);
    if (isError(text)) return text;
    const pattern = scalarText(args, 1);
    if (isError(pattern)) return pattern;
    const returnMode = optionalInt(args, 2, 0);
    if (isError(returnMode)) return returnMode;
    if (returnMode !== 0 && returnMode !== 1 && returnMode !== 2) return ERR.value();
    const flags = caseFlags(args, 3, returnMode === 1);
    if (isError(flags)) return flags;
    const regex = compileRegex(pattern, flags);
    if (isError(regex)) return regex;

    if (returnMode === 1) {
      const hits = collectMatches(text, regex).map((hit) => hit.text);
      return hits.length === 0 ? ERR.na() : [hits];
    }
    const match = regex.exec(text);
    if (!match) return ERR.na();
    if (returnMode === 2) {
      if (match.length <= 1) return [[match[0]]];
      return [match.slice(1).map((group) => group ?? "")];
    }
    return match[0];
  },
  2,
  4,
  false,
  { signature: "REGEXEXTRACT(text, pattern, [return_mode], [case_sensitivity])", category: "Text" },
);

registerFunction(
  "REGEXREPLACE",
  (args) => {
    const text = scalarText(args, 0);
    if (isError(text)) return text;
    const pattern = scalarText(args, 1);
    if (isError(pattern)) return pattern;
    const replacement = scalarText(args, 2);
    if (isError(replacement)) return replacement;
    const occurrence = optionalInt(args, 3, 0);
    if (isError(occurrence)) return occurrence;
    const flags = caseFlags(args, 4, true);
    if (isError(flags)) return flags;
    const regex = compileRegex(pattern, flags);
    if (isError(regex)) return regex;

    if (occurrence === 0) {
      return text.replace(regex, replacement);
    }
    const hits = collectMatches(text, regex);
    const index = occurrence > 0 ? occurrence - 1 : hits.length + occurrence;
    if (index < 0 || index >= hits.length) return text;
    const target = hits[index];
    const singleRegex = compileRegex(pattern, flags.replace("g", ""));
    if (isError(singleRegex)) return singleRegex;
    const substituted = target.text.replace(singleRegex, replacement);
    return `${text.slice(0, target.start)}${substituted}${text.slice(target.end)}`;
  },
  3,
  5,
  false,
  { signature: "REGEXREPLACE(text, pattern, replacement, [occurrence], [case_sensitivity])", category: "Text" },
);
