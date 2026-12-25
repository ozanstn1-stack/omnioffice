/**
 * Eight compact Calc functions added in v11.0.0 (`293 -> 301`):
 * VALUETOTEXT, BASE, DECIMAL, BITAND, BITOR, BITXOR, PDURATION, RRI.
 * All eight already carry `_xlfn.` / `ODF_OWN` metadata in officecore `formula.rs`.
 */
import { registerFunction } from "../registry";
import { ERR, isError, toNumber, toText, type Scalar } from "../scalars";

const MAX_BIT = 281474976710655; // 2^48 - 1

function numArg(args: Scalar[][][], index: number): number | ReturnType<typeof ERR.value> {
  return toNumber(args[index]?.[0]?.[0] ?? 0);
}

function bitOp(args: Scalar[][][], fn: (a: bigint, b: bigint) => bigint): Scalar {
  const a = numArg(args, 0);
  const b = numArg(args, 1);
  if (isError(a)) return a;
  if (isError(b)) return b;
  const ia = Math.trunc(a);
  const ib = Math.trunc(b);
  if (ia < 0 || ib < 0 || ia !== a || ib !== b || ia > MAX_BIT || ib > MAX_BIT) return ERR.num();
  return Number(fn(BigInt(ia), BigInt(ib)));
}

registerFunction(
  "VALUETOTEXT",
  (args) => {
    const val = args[0]?.[0]?.[0] ?? "";
    const fmt = args[1] !== undefined ? toNumber(args[1]?.[0]?.[0] ?? 0) : 0;
    if (isError(fmt)) return fmt;
    const strict = Math.trunc(fmt);
    if (strict !== 0 && strict !== 1) return ERR.value();
    if (isError(val)) return val.code;
    if (typeof val === "boolean") return val ? "TRUE" : "FALSE";
    if (typeof val === "string") return strict === 1 ? `"${val.replace(/"/g, '""')}"` : val;
    return String(val);
  },
  1,
  2,
  true,
  { signature: "VALUETOTEXT(value, [format])", category: "Text" },
);

registerFunction(
  "BASE",
  (args) => {
    const num = numArg(args, 0);
    const rad = numArg(args, 1);
    if (isError(num)) return num;
    if (isError(rad)) return rad;
    const n = Math.trunc(num);
    const r = Math.trunc(rad);
    if (n < 0 || num >= 2 ** 53 || r < 2 || r > 36) return ERR.num();
    let out = n.toString(r).toUpperCase();
    if (args[2] !== undefined) {
      const ml = numArg(args, 2);
      if (isError(ml)) return ml;
      const minLen = Math.trunc(ml);
      if (minLen < 0 || minLen > 255) return ERR.num();
      if (out.length < minLen) out = out.padStart(minLen, "0");
    }
    return out;
  },
  2,
  3,
  false,
  { signature: "BASE(number, radix, [min_length])", category: "Math" },
);

registerFunction(
  "DECIMAL",
  (args) => {
    const raw = args[0]?.[0]?.[0] ?? "";
    if (isError(raw)) return raw;
    const rad = numArg(args, 1);
    if (isError(rad)) return rad;
    const r = Math.trunc(rad);
    if (r < 2 || r > 36) return ERR.num();
    const text = toText(raw).trim().toUpperCase();
    if (!text) return 0;
    let acc = 0;
    for (const ch of text) {
      const code = ch.charCodeAt(0);
      const digit = code >= 48 && code <= 57 ? code - 48 : code >= 65 && code <= 90 ? code - 55 : -1;
      if (digit < 0 || digit >= r) return ERR.num();
      acc = acc * r + digit;
      if (!Number.isFinite(acc)) return ERR.num();
    }
    return acc;
  },
  2,
  2,
  false,
  { signature: "DECIMAL(text, radix)", category: "Math" },
);

registerFunction("BITAND", (args) => bitOp(args, (a, b) => a & b), 2, 2, false, {
  signature: "BITAND(number1, number2)",
  category: "Engineering",
});
registerFunction("BITOR", (args) => bitOp(args, (a, b) => a | b), 2, 2, false, {
  signature: "BITOR(number1, number2)",
  category: "Engineering",
});
registerFunction("BITXOR", (args) => bitOp(args, (a, b) => a ^ b), 2, 2, false, {
  signature: "BITXOR(number1, number2)",
  category: "Engineering",
});

registerFunction(
  "PDURATION",
  (args) => {
    const rate = numArg(args, 0);
    const pv = numArg(args, 1);
    const fv = numArg(args, 2);
    if (isError(rate)) return rate;
    if (isError(pv)) return pv;
    if (isError(fv)) return fv;
    if (rate <= 0 || pv <= 0 || fv <= 0) return ERR.num();
    return (Math.log(fv) - Math.log(pv)) / Math.log(1 + rate);
  },
  3,
  3,
  false,
  { signature: "PDURATION(rate, pv, fv)", category: "Financial" },
);

registerFunction(
  "RRI",
  (args) => {
    const nper = numArg(args, 0);
    const pv = numArg(args, 1);
    const fv = numArg(args, 2);
    if (isError(nper)) return nper;
    if (isError(pv)) return pv;
    if (isError(fv)) return fv;
    if (nper <= 0 || pv <= 0 || fv < 0) return ERR.num();
    return Math.pow(fv / pv, 1 / nper) - 1;
  },
  3,
  3,
  false,
  { signature: "RRI(nper, pv, fv)", category: "Financial" },
);
