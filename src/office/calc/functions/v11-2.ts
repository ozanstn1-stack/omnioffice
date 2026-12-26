/**
 * Sixteen Calc functions added in v11.2.0 (`301 -> 317`):
 * BITLSHIFT, BITRSHIFT, ARABIC, ROMAN, ACOT, COT, CSC, SEC, GAMMA,
 * SKEW.P, ERF.PRECISE, ERFC.PRECISE, WEIBULL.DIST, MUNIT,
 * NETWORKDAYS.INTL, WORKDAY.INTL.
 */
import { registerFunction } from "../registry";
import {
  ERR,
  flatten,
  isError,
  toBool,
  toNumber,
  toText,
  type CellMatrix,
  type FormulaError,
  type Scalar,
} from "../scalars";
import { addDays, dateArg, dateToSerial, holidaySet, serialDay, utc, weekdayIndex } from "./datetime";
import { logGamma, normalCdf } from "./special";

const MAX_BIT = 281474976710655; // 2^48 - 1
const SQRT2 = Math.SQRT2;

function numArg(args: Scalar[][][], index: number): number | FormulaError {
  return toNumber(args[index]?.[0]?.[0] ?? 0);
}

function bitShift(args: Scalar[][][], right: boolean): Scalar {
  const num = numArg(args, 0);
  const shift = numArg(args, 1);
  if (isError(num)) return num;
  if (isError(shift)) return shift;
  const n = Math.trunc(num);
  const s = Math.trunc(shift);
  if (n < 0 || n !== num || n > MAX_BIT || Math.abs(s) > 53) return ERR.num();
  if (n === 0) return 0;
  const eff = right ? -s : s;
  const val = eff >= 0 ? n * 2 ** eff : Math.floor(n / 2 ** -eff);
  if (!Number.isFinite(val) || val > MAX_BIT || val < 0) return ERR.num();
  return Math.trunc(val);
}

registerFunction("BITLSHIFT", (args) => bitShift(args, false), 2, 2, false, {
  signature: "BITLSHIFT(number, shift_amount)",
  category: "Engineering",
});
registerFunction("BITRSHIFT", (args) => bitShift(args, true), 2, 2, false, {
  signature: "BITRSHIFT(number, shift_amount)",
  category: "Engineering",
});

const ROMAN_VAL: Record<string, number> = { I: 1, V: 5, X: 10, L: 50, C: 100, D: 500, M: 1000 };

registerFunction(
  "ARABIC",
  (args) => {
    const raw = args[0]?.[0]?.[0] ?? "";
    if (isError(raw)) return raw;
    let text = toText(raw).trim().toUpperCase();
    if (!text) return 0;
    if (text.length > 255) return ERR.value();
    let sign = 1;
    if (text.startsWith("-")) {
      sign = -1;
      text = text.slice(1);
      if (!text) return ERR.value();
    }
    let total = 0;
    for (let i = 0; i < text.length; i += 1) {
      const cur = ROMAN_VAL[text[i]!];
      if (!cur) return ERR.value();
      const next = i + 1 < text.length ? (ROMAN_VAL[text[i + 1]!] ?? 0) : 0;
      total += cur < next ? -cur : cur;
    }
    return total * sign;
  },
  1,
  1,
  false,
  { signature: "ARABIC(text)", category: "Math" },
);

const ROMAN_STD: Array<[number, string]> = [
  [1000, "M"],
  [900, "CM"],
  [500, "D"],
  [400, "CD"],
  [100, "C"],
  [90, "XC"],
  [50, "L"],
  [40, "XL"],
  [10, "X"],
  [9, "IX"],
  [5, "V"],
  [4, "IV"],
  [1, "I"],
];

function romanClassic(n: number): string {
  let rem = n;
  let out = "";
  for (const [val, sym] of ROMAN_STD) {
    while (rem >= val) {
      out += sym;
      rem -= val;
    }
  }
  return out;
}

function romanConcise(n: number, form: number): string {
  let out = romanClassic(n);
  if (form >= 1) {
    out = out.replace("CMXCIX", "LMVLIV").replace("XCIX", "VCIV").replace("CDXCIX", "LDVLIV");
  }
  if (form >= 2) {
    out = out.replace("LMVLIV", "XMXCIV").replace("LDVLIV", "XDXCIV").replace("XCIX", "IC").replace("CDXC", "XD");
  }
  if (form >= 3) {
    out = out.replace("CMXC", "XM").replace("XCIX", "IC");
  }
  if (form >= 4) {
    out = out.replace("CMXCIX", "IM").replace("CDXCIX", "ID").replace("XCIX", "IC").replace("IL", "IL");
    if (n === 49) return "IL";
    if (n === 99) return "IC";
    if (n === 499) return "ID";
    if (n === 999) return "IM";
  }
  return out;
}

registerFunction(
  "ROMAN",
  (args) => {
    const raw = numArg(args, 0);
    if (isError(raw)) return raw;
    const n = Math.trunc(raw);
    if (n < 0 || n > 3999) return ERR.value();
    if (n === 0) return "";
    let form = 0;
    if (args[1] !== undefined) {
      const f = args[1]?.[0]?.[0];
      if (typeof f === "boolean") form = f ? 0 : 4;
      else {
        const fn = toNumber(f ?? 0);
        if (isError(fn)) return fn;
        form = Math.trunc(fn);
        if (form < 0 || form > 4) return ERR.value();
      }
    }
    return form === 0 ? romanClassic(n) : romanConcise(n, form);
  },
  1,
  2,
  false,
  { signature: "ROMAN(number, [form])", category: "Math" },
);

registerFunction(
  "ACOT",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    return Math.PI / 2 - Math.atan(x);
  },
  1,
  1,
  false,
  { signature: "ACOT(number)", category: "Math" },
);

registerFunction(
  "COT",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    const s = Math.sin(x);
    if (Math.abs(s) === 0) return ERR.div();
    return Math.cos(x) / s;
  },
  1,
  1,
  false,
  { signature: "COT(number)", category: "Math" },
);

registerFunction(
  "CSC",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    const s = Math.sin(x);
    if (Math.abs(s) === 0) return ERR.div();
    return 1 / s;
  },
  1,
  1,
  false,
  { signature: "CSC(number)", category: "Math" },
);

registerFunction(
  "SEC",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    const c = Math.cos(x);
    if (Math.abs(c) === 0) return ERR.div();
    return 1 / c;
  },
  1,
  1,
  false,
  { signature: "SEC(number)", category: "Math" },
);

registerFunction(
  "GAMMA",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    if (x <= 0 && Number.isInteger(x)) return ERR.num();
    const out = x > 0 ? Math.exp(logGamma(x)) : Math.PI / (Math.sin(Math.PI * x) * Math.exp(logGamma(1 - x)));
    return Number.isFinite(out) ? out : ERR.num();
  },
  1,
  1,
  false,
  { signature: "GAMMA(number)", category: "Math" },
);

registerFunction(
  "SKEW.P",
  (args) => {
    const nums: number[] = [];
    for (const v of flatten(args)) {
      if (typeof v === "number" && Number.isFinite(v)) nums.push(v);
      else if (isError(v)) return v;
    }
    const n = nums.length;
    if (n < 3) return ERR.div();
    const mean = nums.reduce((a, b) => a + b, 0) / n;
    let m2 = 0;
    let m3 = 0;
    for (const x of nums) {
      const d = x - mean;
      m2 += d * d;
      m3 += d * d * d;
    }
    const sd = Math.sqrt(m2 / n);
    if (sd === 0) return ERR.div();
    return m3 / n / (sd * sd * sd);
  },
  1,
  255,
  false,
  { signature: "SKEW.P(number1, [number2], ...)", category: "Statistics" },
);

registerFunction(
  "ERF.PRECISE",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    return 2 * normalCdf(x * SQRT2) - 1;
  },
  1,
  1,
  false,
  { signature: "ERF.PRECISE(x)", category: "Engineering" },
);

registerFunction(
  "ERFC.PRECISE",
  (args) => {
    const x = numArg(args, 0);
    if (isError(x)) return x;
    return 2 * normalCdf(-x * SQRT2);
  },
  1,
  1,
  false,
  { signature: "ERFC.PRECISE(x)", category: "Engineering" },
);

registerFunction(
  "WEIBULL.DIST",
  (args) => {
    const x = numArg(args, 0);
    const alpha = numArg(args, 1);
    const beta = numArg(args, 2);
    const cumRaw = args[3]?.[0]?.[0] ?? false;
    if (isError(x)) return x;
    if (isError(alpha)) return alpha;
    if (isError(beta)) return beta;
    const cum = toBool(cumRaw);
    if (isError(cum)) return cum;
    if (x < 0 || alpha <= 0 || beta <= 0) return ERR.num();
    const ratio = x / beta;
    const pow = ratio ** alpha;
    if (cum) return 1 - Math.exp(-pow);
    if (x === 0) return alpha < 1 ? ERR.num() : alpha === 1 ? 1 / beta : 0;
    return (alpha / beta) * ratio ** (alpha - 1) * Math.exp(-pow);
  },
  4,
  4,
  false,
  { signature: "WEIBULL.DIST(x, alpha, beta, cumulative)", category: "Statistics" },
);

registerFunction(
  "MUNIT",
  (args) => {
    const raw = numArg(args, 0);
    if (isError(raw)) return raw;
    const d = Math.trunc(raw);
    if (d < 1 || d > 100) return ERR.value();
    const out: CellMatrix = [];
    for (let r = 0; r < d; r += 1) {
      const row: Scalar[] = [];
      for (let c = 0; c < d; c += 1) row.push(r === c ? 1 : 0);
      out.push(row);
    }
    return out;
  },
  1,
  1,
  false,
  { signature: "MUNIT(dimension)", category: "Math" },
);

const EXCEL_WEEKENDS: Record<number, string> = {
  1: "0000011",
  2: "1000001",
  3: "1100000",
  4: "0110000",
  5: "0011000",
  6: "0001100",
  7: "0000110",
  11: "0000001",
  12: "1000000",
  13: "0100000",
  14: "0010000",
  15: "0001000",
  16: "0000100",
  17: "0000010",
};

function parseWeekendMask(arg: Scalar[][] | undefined): boolean[] | FormulaError {
  if (!arg || arg[0]?.[0] === undefined || arg[0][0] === "") {
    return [false, false, false, false, false, true, true];
  }
  const raw = arg[0][0];
  if (isError(raw)) return raw;
  if (typeof raw === "string") {
    const mask = raw.trim();
    if (/^[01]{7}$/.test(mask)) {
      if (mask === "1111111") return ERR.value();
      return [...mask].map((ch) => ch === "1");
    }
  }
  const code = toNumber(raw);
  if (isError(code)) return ERR.value();
  const str = EXCEL_WEEKENDS[Math.trunc(code)];
  if (!str) return ERR.num();
  return [...str].map((ch) => ch === "1");
}

registerFunction(
  "NETWORKDAYS.INTL",
  (args) => {
    const start = dateArg(args, 0);
    if (isError(start)) return start;
    const end = dateArg(args, 1);
    if (isError(end)) return end;
    const weekend = parseWeekendMask(args[2]);
    if (isError(weekend)) return weekend;
    const startSerial = dateToSerial(start);
    const endSerial = dateToSerial(end);
    const holidays = holidaySet(args.slice(3), Math.min(startSerial, endSerial), Math.max(startSerial, endSerial));
    let from = utc(start);
    let to = utc(end);
    let sign = 1;
    if (from > to) {
      [from, to] = [to, from];
      sign = -1;
    }
    let count = 0;
    for (let day = from.getTime(); day <= to.getTime(); day += 86_400_000) {
      const date = new Date(day);
      if (weekend[weekdayIndex(date)]) continue;
      if (holidays.has(serialDay(dateToSerial(date)))) continue;
      count += 1;
    }
    return count * sign;
  },
  2,
  5,
  false,
  { signature: 'NETWORKDAYS.INTL(start, end, [weekend], [holidays], ["TR"])', category: "Date" },
);

registerFunction(
  "WORKDAY.INTL",
  (args) => {
    const start = dateArg(args, 0);
    if (isError(start)) return start;
    const days = numArg(args, 1);
    if (isError(days)) return days;
    const weekend = parseWeekendMask(args[2]);
    if (isError(weekend)) return weekend;
    const startSerial = dateToSerial(start);
    const reach = Math.abs(Math.trunc(days)) * 7 + 40;
    const holidays = holidaySet(args.slice(3), startSerial - reach, startSerial + reach);
    const step = days >= 0 ? 1 : -1;
    let remaining = Math.abs(Math.trunc(days));
    let cursor = utc(start);
    while (remaining > 0) {
      cursor = addDays(cursor, step);
      if (weekend[weekdayIndex(cursor)]) continue;
      if (holidays.has(serialDay(dateToSerial(cursor)))) continue;
      remaining -= 1;
    }
    return dateToSerial(cursor);
  },
  2,
  5,
  false,
  { signature: 'WORKDAY.INTL(start, days, [weekend], [holidays], ["TR"])', category: "Date" },
);
