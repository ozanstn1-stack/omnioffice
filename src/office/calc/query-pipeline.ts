/** Lightweight offline Power Query-style transformation pipeline for Calc tables. */

export type FilterOp = "eq" | "neq" | "contains" | "startsWith" | "gt" | "lt" | "nonEmpty";
export type TrimCasing = "keep" | "upper" | "lower" | "title";
export type AggKind = "count" | "sum" | "avg" | "min" | "max";

export type QueryStep =
  | { id: string; kind: "filter"; column: number; op: FilterOp; value: string }
  | { id: string; kind: "sort"; column: number; direction: "asc" | "desc" }
  | { id: string; kind: "dedupe"; columns: number[] }
  | { id: string; kind: "trimClean"; columns: number[]; casing: TrimCasing }
  | { id: string; kind: "splitColumn"; column: number; delimiter: string; maxParts: number }
  | { id: string; kind: "mergeColumns"; columns: number[]; separator: string; newHeader: string }
  | { id: string; kind: "groupAggregate"; groupBy: number; valueColumn: number; agg: AggKind };

export interface QueryTable {
  headers: string[];
  rows: string[][];
}

function toNum(raw: string): number {
  const normalized = raw.trim().replace(/\s+/g, "").replace(",", ".");
  return Number(normalized);
}

function trTitle(text: string): string {
  return text
    .toLocaleLowerCase("tr-TR")
    .split(/(\s+)/)
    .map((part) => (part.trim() ? part[0]!.toLocaleUpperCase("tr-TR") + part.slice(1) : part))
    .join("");
}

function applyCasing(text: string, casing: TrimCasing): string {
  if (casing === "upper") return text.toLocaleUpperCase("tr-TR");
  if (casing === "lower") return text.toLocaleLowerCase("tr-TR");
  if (casing === "title") return trTitle(text);
  return text;
}

function matchesFilter(cell: string, op: FilterOp, target: string): boolean {
  if (op === "nonEmpty") return cell.trim().length > 0;
  const left = cell.trim().toLocaleLowerCase("tr-TR");
  const right = target.trim().toLocaleLowerCase("tr-TR");
  if (op === "eq") return left === right;
  if (op === "neq") return left !== right;
  if (op === "contains") return left.includes(right);
  if (op === "startsWith") return left.startsWith(right);
  const a = toNum(cell);
  const b = toNum(target);
  if (!Number.isFinite(a) || !Number.isFinite(b)) return false;
  return op === "gt" ? a > b : a < b;
}

export function runQueryPipeline(input: QueryTable, steps: QueryStep[]): QueryTable {
  let headers = [...input.headers];
  let rows = input.rows.map((row) => headers.map((_, idx) => row[idx] ?? ""));

  for (const step of steps) {
    if (step.kind === "filter") {
      rows = rows.filter((row) => matchesFilter(row[step.column] ?? "", step.op, step.value));
    } else if (step.kind === "sort") {
      const dir = step.direction === "desc" ? -1 : 1;
      rows = [...rows].sort((a, b) => {
        const av = a[step.column] ?? "";
        const bv = b[step.column] ?? "";
        const an = toNum(av);
        const bn = toNum(bv);
        if (av.trim() !== "" && bv.trim() !== "" && Number.isFinite(an) && Number.isFinite(bn)) {
          return (an - bn) * dir;
        }
        return av.localeCompare(bv, "tr-TR") * dir;
      });
    } else if (step.kind === "dedupe") {
      const cols = step.columns.length ? step.columns : headers.map((_, idx) => idx);
      const seen = new Set<string>();
      rows = rows.filter((row) => {
        const key = JSON.stringify(cols.map((col) => (row[col] ?? "").trim().toLocaleLowerCase("tr-TR")));
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
    } else if (step.kind === "trimClean") {
      const cols = new Set(step.columns.length ? step.columns : headers.map((_, idx) => idx));
      rows = rows.map((row) =>
        row.map((cell, idx) => (cols.has(idx) ? applyCasing(cell.replace(/\s+/g, " ").trim(), step.casing) : cell)),
      );
    } else if (step.kind === "splitColumn") {
      const delim = step.delimiter || ",";
      const parts = Math.max(2, Math.min(8, Math.floor(step.maxParts || 2)));
      const baseName = headers[step.column] ?? `Col${step.column + 1}`;
      const newHeaders = Array.from({ length: parts }, (_, i) => `${baseName}_${i + 1}`);
      headers = [...headers.slice(0, step.column), ...newHeaders, ...headers.slice(step.column + 1)];
      rows = rows.map((row) => {
        const raw = (row[step.column] ?? "").split(delim);
        const sliced = Array.from({ length: parts }, (_, i) => {
          if (i < parts - 1) return (raw[i] ?? "").trim();
          return raw.slice(i).join(delim).trim();
        });
        return [...row.slice(0, step.column), ...sliced, ...row.slice(step.column + 1)];
      });
    } else if (step.kind === "mergeColumns") {
      if (!step.columns.length) continue;
      headers = [...headers, step.newHeader.trim() || "Merged"];
      rows = rows.map((row) => [
        ...row,
        step.columns
          .map((col) => (row[col] ?? "").trim())
          .filter(Boolean)
          .join(step.separator),
      ]);
    } else if (step.kind === "groupAggregate") {
      const buckets = new Map<string, string[]>();
      for (const row of rows) {
        const key = (row[step.groupBy] ?? "").trim();
        const list = buckets.get(key) ?? [];
        list.push(row[step.valueColumn] ?? "");
        buckets.set(key, list);
      }
      const groupName = headers[step.groupBy] ?? "Group";
      const valName = headers[step.valueColumn] ?? "Value";
      headers = [groupName, `${step.agg.toUpperCase()}(${valName})`];
      rows = [...buckets.entries()].map(([key, vals]) => {
        if (step.agg === "count") return [key, String(vals.length)];
        const nums = vals.map(toNum).filter(Number.isFinite);
        if (!nums.length) return [key, "0"];
        let res = 0;
        if (step.agg === "sum") res = nums.reduce((a, b) => a + b, 0);
        else if (step.agg === "avg") res = nums.reduce((a, b) => a + b, 0) / nums.length;
        else if (step.agg === "min") res = Math.min(...nums);
        else res = Math.max(...nums);
        return [key, Number.isInteger(res) ? String(res) : res.toFixed(4).replace(/\.?0+$/, "")];
      });
    }
  }

  return { headers, rows };
}

export function serializeQueryRecipe(name: string, steps: QueryStep[]): string {
  return JSON.stringify({ version: 1, name: name.trim() || "Query", steps }, null, 2);
}

const VALID_KINDS = new Set(["filter", "sort", "dedupe", "trimClean", "splitColumn", "mergeColumns", "groupAggregate"]);

export function parseQueryRecipe(json: string): { name: string; steps: QueryStep[] } {
  const parsed = JSON.parse(json) as { name?: unknown; steps?: unknown };
  if (!parsed || typeof parsed !== "object" || !Array.isArray(parsed.steps)) {
    throw new Error("Invalid query recipe: missing steps array");
  }
  const steps: QueryStep[] = parsed.steps.map((step, idx) => {
    if (!step || typeof step !== "object" || !VALID_KINDS.has(String((step as { kind?: unknown }).kind))) {
      throw new Error(`Invalid query step at index ${idx}`);
    }
    return step as QueryStep;
  });
  return { name: typeof parsed.name === "string" && parsed.name.trim() ? parsed.name.trim() : "Query", steps };
}
