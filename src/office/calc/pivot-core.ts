/**
 * Pure key ordering, sorting, and aggregation helpers for Pivot tables.
 */
import type { PivotSortOrder, PivotTable, PivotValueField } from "../../lib/office-types";
import { compareScalars, isError, toNumber, toText, type Scalar } from "./formula";

export interface PivotRecord {
  row: string[];
  column: string[];
  values: Scalar[];
}

export function compareKeyTuples(left: string[], right: string[]): number {
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const comparison = compareScalars(left[index] ?? "", right[index] ?? "");
    if (comparison !== 0) return comparison;
  }
  return 0;
}

export function distinctKeys(keys: string[][]): string[][] {
  const seen = new Map<string, string[]>();
  for (const key of keys) {
    const signature = key.map((value) => value.toUpperCase()).join("\u0000");
    if (!seen.has(signature)) seen.set(signature, key);
  }
  return [...seen.values()].sort(compareKeyTuples);
}

export function aggregateRecords(
  records: PivotRecord[],
  valueIndex: number,
  aggregation: PivotValueField["aggregation"],
): Scalar {
  const raw = records.map((record) => record.values[valueIndex] ?? "");
  if (aggregation === "count") {
    return raw.filter((value) => !isError(value) && toText(value) !== "").length;
  }
  if (aggregation === "countDistinct") {
    const unique = new Set<string>();
    for (const value of raw) {
      if (!isError(value)) {
        const trimmed = toText(value).trim();
        if (trimmed !== "") unique.add(trimmed.toUpperCase());
      }
    }
    return unique.size;
  }
  const numbers: number[] = [];
  for (const value of raw) {
    const number = toNumber(value);
    if (!isError(number) && toText(value) !== "") numbers.push(number);
  }
  if (numbers.length === 0) return "";
  switch (aggregation) {
    case "sum":
      return numbers.reduce((sum, value) => sum + value, 0);
    case "average":
      return numbers.reduce((sum, value) => sum + value, 0) / numbers.length;
    case "min":
      return Math.min(...numbers);
    case "max":
      return Math.max(...numbers);
    default:
      return "";
  }
}

export function rowSignature(key: string[]): string {
  return key.map((value) => (value === "" ? "(blank)" : value)).join("\u0000");
}

export function sortRowKeys(
  rowKeys: string[][],
  records: PivotRecord[],
  firstAgg: PivotValueField["aggregation"],
  sortBy?: PivotSortOrder,
): string[][] {
  if (sortBy === "label_desc") {
    return [...rowKeys].sort((left, right) => compareKeyTuples(right, left));
  }
  if (sortBy === "value_asc" || sortBy === "value_desc") {
    const desc = sortBy === "value_desc";
    const scores = new Map<string, number | null>();
    for (const key of rowKeys) {
      const sig = rowSignature(key);
      const matching = records.filter((record) => rowSignature(record.row) === sig);
      const val = aggregateRecords(matching, 0, firstAgg);
      scores.set(sig, typeof val === "number" && Number.isFinite(val) ? val : null);
    }
    return [...rowKeys].sort((left, right) => {
      const a = scores.get(rowSignature(left)) ?? null;
      const b = scores.get(rowSignature(right)) ?? null;
      if (a !== null && b !== null) {
        const diff = desc ? b - a : a - b;
        if (diff !== 0) return diff;
      } else if (a !== null || b !== null) {
        return a !== null ? -1 : 1;
      }
      return compareKeyTuples(left, right);
    });
  }
  return rowKeys;
}

export function buildPivotHeader(pivot: PivotTable, columnKeys: string[][], addRowTotals: boolean): Scalar[][] {
  const header: Scalar[][] = [];
  const leadingHeaders: Scalar[] = pivot.rows.length > 0 ? [...pivot.rows] : ["Pivot"];
  const valueCount = pivot.values.length;
  const labelCols = Math.max(pivot.rows.length, 1);
  if (pivot.columns.length > 0) {
    header.push([
      ...leadingHeaders,
      ...columnKeys.flatMap((key) => Array.from({ length: valueCount }, () => key.join(" / "))),
      ...(addRowTotals ? Array.from({ length: valueCount }, () => "Grand Total") : []),
    ]);
    if (valueCount > 1) {
      header.push([
        ...Array.from({ length: labelCols }, () => ""),
        ...columnKeys.flatMap(() => pivot.values.map((entry) => `${entry.field} (${entry.aggregation})`)),
        ...(addRowTotals ? pivot.values.map((entry) => `${entry.field} (${entry.aggregation})`) : []),
      ]);
    }
  } else {
    header.push([...leadingHeaders, ...pivot.values.map((entry) => `${entry.field} (${entry.aggregation})`)]);
  }
  return header;
}

export type PivotEditDraft = Pick<
  PivotTable,
  "rows" | "columns" | "values" | "filters" | "showRowTotals" | "showColumnTotals" | "sortBy"
>;

export function applyPivotEdit(
  existing: PivotTable[],
  editing: PivotTable | null,
  sourceSheet: string,
  source: string,
  anchor: string,
  draft: PivotEditDraft,
): PivotTable[] {
  if (editing) {
    return existing.map((item) => (item.id === editing.id ? { ...item, ...draft } : item));
  }
  const pivot: PivotTable = {
    id: crypto.randomUUID(),
    name: `Pivot${existing.length + 1}`,
    sourceSheet,
    source,
    anchor,
    ...draft,
  };
  return [...existing, pivot];
}
