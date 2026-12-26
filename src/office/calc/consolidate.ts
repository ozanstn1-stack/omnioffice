/**
 * Pure-TS Data Consolidate engine supporting positional and label-aligned
 * multi-sheet range aggregation (`sum`, `average`, `count`, `min`, `max`).
 */
import type { Workbook } from "../../lib/office-types";
import { computeSheetValues } from "./cells";
import { formatAddress, parseAddress } from "./formula";
import type { CellMatrix, Scalar } from "./scalars";

export type ConsolidateOp = "sum" | "average" | "count" | "min" | "max";
export type ConsolidateMode = "position" | "byLabels";

export interface ConsolidateSource {
  sheetName: string;
  range: string;
}

export interface ConsolidateRequest {
  op: ConsolidateOp;
  mode: ConsolidateMode;
  sources: ConsolidateSource[];
}

export interface ConsolidateResult {
  matrix: CellMatrix;
  sourceCount: number;
  rows: number;
  cols: number;
}

function parseBounds(raw: string): { r0: number; c0: number; r1: number; c1: number } | null {
  const parts = raw.trim().toUpperCase().split(":");
  const start = parseAddress(parts[0] ?? "");
  const end = parseAddress(parts[1] ?? parts[0] ?? "");
  if (!start || !end) return null;
  return {
    r0: Math.min(start.row, end.row),
    c0: Math.min(start.col, end.col),
    r1: Math.max(start.row, end.row),
    c1: Math.max(start.col, end.col),
  };
}

function aggregate(values: number[], op: ConsolidateOp): Scalar {
  if (op === "count") return values.length;
  if (values.length === 0) return "";
  if (op === "sum") return values.reduce((a, b) => a + b, 0);
  if (op === "average") return values.reduce((a, b) => a + b, 0) / values.length;
  if (op === "min") return Math.min(...values);
  return Math.max(...values);
}

function pushNumeric(bucket: number[], value: unknown): void {
  if (typeof value === "number" && Number.isFinite(value)) {
    bucket.push(value);
  }
}

export function consolidateRanges(workbook: Workbook, request: ConsolidateRequest): ConsolidateResult {
  const grids: CellMatrix[] = [];
  for (const src of request.sources) {
    const sheet = workbook.sheets.find((s) => s.name === src.sheetName);
    const bounds = parseBounds(src.range);
    if (!sheet || !bounds) continue;
    const vals = computeSheetValues(workbook, sheet);
    const grid: CellMatrix = [];
    for (let r = bounds.r0; r <= bounds.r1; r += 1) {
      const row: Scalar[] = [];
      for (let c = bounds.c0; c <= bounds.c1; c += 1) {
        const raw = vals.get(formatAddress(r, c));
        row.push(typeof raw === "number" || typeof raw === "string" || typeof raw === "boolean" ? raw : "");
      }
      grid.push(row);
    }
    if (grid.length > 0) grids.push(grid);
  }

  if (grids.length === 0) {
    return { matrix: [], sourceCount: 0, rows: 0, cols: 0 };
  }

  if (request.mode === "position") {
    const rows = Math.max(...grids.map((g) => g.length));
    const cols = Math.max(...grids.map((g) => Math.max(0, ...g.map((r) => r.length))));
    const matrix: CellMatrix = [];
    for (let r = 0; r < rows; r += 1) {
      const line: Scalar[] = [];
      for (let c = 0; c < cols; c += 1) {
        const bucket: number[] = [];
        for (const g of grids) pushNumeric(bucket, g[r]?.[c]);
        line.push(aggregate(bucket, request.op));
      }
      matrix.push(line);
    }
    return { matrix, sourceCount: grids.length, rows, cols };
  }

  // Label-aligned mode: row 0 = column headers, col 0 = row labels.
  const rowKeys: string[] = [];
  const colKeys: string[] = [];
  const rowSet = new Set<string>();
  const colSet = new Set<string>();
  const buckets = new Map<string, number[]>();

  for (const g of grids) {
    const header = g[0] ?? [];
    for (let c = 1; c < header.length; c += 1) {
      const ck = String(header[c] ?? "").trim();
      if (!ck || colSet.has(ck)) continue;
      colSet.add(ck);
      colKeys.push(ck);
    }
    for (let r = 1; r < g.length; r += 1) {
      const rk = String(g[r]?.[0] ?? "").trim();
      if (!rk) continue;
      if (!rowSet.has(rk)) {
        rowSet.add(rk);
        rowKeys.push(rk);
      }
      for (let c = 1; c < header.length; c += 1) {
        const ck = String(header[c] ?? "").trim();
        if (!ck) continue;
        const key = `${rk}\0${ck}`;
        let list = buckets.get(key);
        if (!list) {
          list = [];
          buckets.set(key, list);
        }
        pushNumeric(list, g[r]?.[c]);
      }
    }
  }

  const matrix: CellMatrix = [["", ...colKeys]];
  for (const rk of rowKeys) {
    const line: Scalar[] = [rk];
    for (const ck of colKeys) {
      line.push(aggregate(buckets.get(`${rk}\0${ck}`) ?? [], request.op));
    }
    matrix.push(line);
  }
  return {
    matrix,
    sourceCount: grids.length,
    rows: matrix.length,
    cols: colKeys.length + 1,
  };
}
