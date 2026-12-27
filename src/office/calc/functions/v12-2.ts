/**
 * Seventeen engineering & unit-conversion Calc functions added in v12.2.0 (`317 -> 334`):
 * BIN2DEC, DEC2BIN, HEX2DEC, DEC2HEX, OCT2DEC, DEC2OCT,
 * COMPLEX, IMREAL, IMAGINARY, IMABS, IMSUM, IMSUB, IMPRODUCT, IMDIV,
 * CONVERT, DELTA, GESTEP.
 */
import { registerFunction } from "../registry";
import { ERR, isError, toNumber, toText, type FormulaError, type Scalar } from "../scalars";

const MAX_TWOS = 511; // 10-bit signed max for Excel base functions

function parseBase(raw: Scalar, radix: 2 | 8 | 16): number | FormulaError {
  if (isError(raw)) return raw;
  const s = toText(raw).trim().toUpperCase();
  const re = radix === 2 ? /^[01]{1,10}$/ : radix === 8 ? /^[0-7]{1,10}$/ : /^[0-9A-F]{1,10}$/;
  if (!re.test(s)) return ERR.num();
  const val = Number.parseInt(s, radix);
  const bits = radix === 2 ? 10 : radix === 8 ? 30 : 40;
  const half = 2 ** (bits - 1);
  return s.length === 10 && val >= half ? val - 2 ** bits : val;
}

function formatBase(numArg: Scalar, placesArg: Scalar | undefined, radix: 2 | 8 | 16): Scalar {
  const num = toNumber(numArg);
  if (isError(num)) return num;
  const n = Math.trunc(num);
  const min = radix === 2 ? -512 : radix === 8 ? -536870912 : -549755813888;
  const max = radix === 2 ? MAX_TWOS : radix === 8 ? 536870911 : 549755813887;
  if (n < min || n > max) return ERR.num();
  if (n < 0) {
    const bits = radix === 2 ? 10 : radix === 8 ? 30 : 40;
    return (2 ** bits + n)
      .toString(radix)
      .toUpperCase()
      .padStart(10, radix === 2 ? "1" : radix === 8 ? "7" : "F");
  }
  let out = n.toString(radix).toUpperCase();
  if (placesArg !== undefined) {
    const pl = toNumber(placesArg);
    if (isError(pl)) return pl;
    const p = Math.trunc(pl);
    if (p < 1 || p > 10 || out.length > p) return ERR.num();
    out = out.padStart(p, "0");
  }
  return out;
}

registerFunction("BIN2DEC", (a) => parseBase(a[0]?.[0]?.[0] ?? "", 2), 1, 1, false, {
  signature: "BIN2DEC(number)",
  category: "Engineering",
});
registerFunction("OCT2DEC", (a) => parseBase(a[0]?.[0]?.[0] ?? "", 8), 1, 1, false, {
  signature: "OCT2DEC(number)",
  category: "Engineering",
});
registerFunction("HEX2DEC", (a) => parseBase(a[0]?.[0]?.[0] ?? "", 16), 1, 1, false, {
  signature: "HEX2DEC(number)",
  category: "Engineering",
});
registerFunction("DEC2BIN", (a) => formatBase(a[0]?.[0]?.[0] ?? 0, a[1]?.[0]?.[0], 2), 1, 2, false, {
  signature: "DEC2BIN(number, [places])",
  category: "Engineering",
});
registerFunction("DEC2OCT", (a) => formatBase(a[0]?.[0]?.[0] ?? 0, a[1]?.[0]?.[0], 8), 1, 2, false, {
  signature: "DEC2OCT(number, [places])",
  category: "Engineering",
});
registerFunction("DEC2HEX", (a) => formatBase(a[0]?.[0]?.[0] ?? 0, a[1]?.[0]?.[0], 16), 1, 2, false, {
  signature: "DEC2HEX(number, [places])",
  category: "Engineering",
});

interface Complex {
  re: number;
  im: number;
  s: string;
}

function parseComplex(raw: Scalar): Complex | FormulaError {
  if (isError(raw)) return raw;
  const text = toText(raw).trim();
  if (!text) return ERR.num();
  const suffixMatch = text.match(/[ij]$/);
  if (!suffixMatch) {
    const re = Number(text);
    return Number.isFinite(re) ? { re, im: 0, s: "i" } : ERR.num();
  }
  const s = suffixMatch[0];
  const body = text.slice(0, -1);
  if (body === "" || body === "+") return { re: 0, im: 1, s };
  if (body === "-") return { re: 0, im: -1, s };
  const split = body.match(/^([+-]?\d*\.?\d+(?:[eE][+-]?\d+)?)([+-]\d*\.?\d*(?:[eE][+-]?\d+)?)$/);
  if (split) {
    const re = Number(split[1]);
    const imStr = split[2]!;
    const im = imStr === "+" ? 1 : imStr === "-" ? -1 : Number(imStr);
    if (Number.isFinite(re) && Number.isFinite(im)) return { re, im, s };
  }
  const im = Number(body);
  return Number.isFinite(im) ? { re: 0, im, s } : ERR.num();
}

function fmtComplex(re: number, im: number, s = "i"): string {
  const clean = (v: number) => (Math.abs(v) < 1e-12 ? 0 : Number(v.toPrecision(12)));
  const r = clean(re);
  const i = clean(im);
  if (i === 0) return String(r);
  const imPart = Math.abs(i) === 1 ? s : `${Math.abs(i)}${s}`;
  if (r === 0) return i < 0 ? `-${imPart}` : imPart;
  return `${r}${i < 0 ? "-" : "+"}${imPart}`;
}

registerFunction(
  "COMPLEX",
  (a) => {
    const re = toNumber(a[0]?.[0]?.[0] ?? 0);
    const im = toNumber(a[1]?.[0]?.[0] ?? 0);
    if (isError(re)) return re;
    if (isError(im)) return im;
    const s = a[2] ? toText(a[2]?.[0]?.[0] ?? "i") : "i";
    if (s !== "i" && s !== "j") return ERR.value();
    return fmtComplex(re, im, s);
  },
  2,
  3,
  false,
  { signature: "COMPLEX(real, i_num, [suffix])", category: "Engineering" },
);

registerFunction(
  "IMREAL",
  (a) => {
    const c = parseComplex(a[0]?.[0]?.[0] ?? "");
    return isError(c) ? c : c.re;
  },
  1,
  1,
  false,
  { signature: "IMREAL(inumber)", category: "Engineering" },
);

registerFunction(
  "IMAGINARY",
  (a) => {
    const c = parseComplex(a[0]?.[0]?.[0] ?? "");
    return isError(c) ? c : c.im;
  },
  1,
  1,
  false,
  { signature: "IMAGINARY(inumber)", category: "Engineering" },
);

registerFunction(
  "IMABS",
  (a) => {
    const c = parseComplex(a[0]?.[0]?.[0] ?? "");
    return isError(c) ? c : Math.hypot(c.re, c.im);
  },
  1,
  1,
  false,
  { signature: "IMABS(inumber)", category: "Engineering" },
);

registerFunction(
  "IMSUM",
  (a) => {
    let re = 0;
    let im = 0;
    let s = "i";
    for (const mat of a) {
      for (const row of mat) {
        for (const cell of row) {
          const c = parseComplex(cell);
          if (isError(c)) return c;
          re += c.re;
          im += c.im;
          if (c.im !== 0) s = c.s;
        }
      }
    }
    return fmtComplex(re, im, s);
  },
  1,
  255,
  false,
  { signature: "IMSUM(inumber1, [inumber2], ...)", category: "Engineering" },
);

registerFunction(
  "IMSUB",
  (a) => {
    const c1 = parseComplex(a[0]?.[0]?.[0] ?? "");
    const c2 = parseComplex(a[1]?.[0]?.[0] ?? "");
    if (isError(c1)) return c1;
    if (isError(c2)) return c2;
    return fmtComplex(c1.re - c2.re, c1.im - c2.im, c1.s);
  },
  2,
  2,
  false,
  { signature: "IMSUB(inumber1, inumber2)", category: "Engineering" },
);

registerFunction(
  "IMPRODUCT",
  (a) => {
    let re = 1;
    let im = 0;
    let s = "i";
    for (const mat of a) {
      for (const row of mat) {
        for (const cell of row) {
          const c = parseComplex(cell);
          if (isError(c)) return c;
          const nr = re * c.re - im * c.im;
          const ni = re * c.im + im * c.re;
          re = nr;
          im = ni;
          if (c.im !== 0) s = c.s;
        }
      }
    }
    return fmtComplex(re, im, s);
  },
  1,
  255,
  false,
  { signature: "IMPRODUCT(inumber1, [inumber2], ...)", category: "Engineering" },
);

registerFunction(
  "IMDIV",
  (a) => {
    const c1 = parseComplex(a[0]?.[0]?.[0] ?? "");
    const c2 = parseComplex(a[1]?.[0]?.[0] ?? "");
    if (isError(c1)) return c1;
    if (isError(c2)) return c2;
    const denom = c2.re * c2.re + c2.im * c2.im;
    if (denom === 0) return ERR.num();
    return fmtComplex((c1.re * c2.re + c1.im * c2.im) / denom, (c1.im * c2.re - c1.re * c2.im) / denom, c1.s);
  },
  2,
  2,
  false,
  { signature: "IMDIV(inumber1, inumber2)", category: "Engineering" },
);

const UNITS: Record<string, [string, number]> = {
  g: ["m", 1],
  kg: ["m", 1000],
  mg: ["m", 0.001],
  ton: ["m", 907184.74],
  t: ["m", 1000000],
  lbm: ["m", 453.59237],
  ozm: ["m", 28.349523125],
  m: ["l", 1],
  km: ["l", 1000],
  cm: ["l", 0.01],
  mm: ["l", 0.001],
  mi: ["l", 1609.344],
  ft: ["l", 0.3048],
  in: ["l", 0.0254],
  yd: ["l", 0.9144],
  sec: ["t", 1],
  mn: ["t", 60],
  hr: ["t", 3600],
  day: ["t", 86400],
  yr: ["t", 31557600],
  m2: ["a", 1],
  km2: ["a", 1e6],
  ha: ["a", 10000],
  ft2: ["a", 0.09290304],
  l: ["v", 1],
  ml: ["v", 0.001],
  m3: ["v", 1000],
  gal: ["v", 3.785411784],
  byte: ["d", 1],
  kbyte: ["d", 1024],
  Mbyte: ["d", 1048576],
  Gbyte: ["d", 1073741824],
  "m/s": ["s", 1],
  "km/h": ["s", 1 / 3.6],
  mph: ["s", 0.44704],
};

function convertTemp(v: number, from: string, to: string): number | null {
  const c = from === "C" ? v : from === "F" ? ((v - 32) * 5) / 9 : from === "K" ? v - 273.15 : null;
  if (c === null) return null;
  return to === "C" ? c : to === "F" ? (c * 9) / 5 + 32 : to === "K" ? c + 273.15 : null;
}

registerFunction(
  "CONVERT",
  (a) => {
    const n = toNumber(a[0]?.[0]?.[0] ?? 0);
    if (isError(n)) return n;
    const from = toText(a[1]?.[0]?.[0] ?? "").trim();
    const to = toText(a[2]?.[0]?.[0] ?? "").trim();
    const tVal = convertTemp(n, from, to);
    if (tVal !== null) return tVal;
    const u1 = UNITS[from];
    const u2 = UNITS[to];
    if (!u1 || !u2 || u1[0] !== u2[0]) return ERR.na();
    return (n * u1[1]) / u2[1];
  },
  3,
  3,
  false,
  { signature: "CONVERT(number, from_unit, to_unit)", category: "Engineering" },
);

registerFunction(
  "DELTA",
  (a) => {
    const n1 = toNumber(a[0]?.[0]?.[0] ?? 0);
    const n2 = a[1] ? toNumber(a[1]?.[0]?.[0] ?? 0) : 0;
    if (isError(n1)) return n1;
    if (isError(n2)) return n2;
    return n1 === n2 ? 1 : 0;
  },
  1,
  2,
  false,
  { signature: "DELTA(number1, [number2])", category: "Engineering" },
);

registerFunction(
  "GESTEP",
  (a) => {
    const n = toNumber(a[0]?.[0]?.[0] ?? 0);
    const step = a[1] ? toNumber(a[1]?.[0]?.[0] ?? 0) : 0;
    if (isError(n)) return n;
    if (isError(step)) return step;
    return n >= step ? 1 : 0;
  },
  1,
  2,
  false,
  { signature: "GESTEP(number, [step])", category: "Engineering" },
);
