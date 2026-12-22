/**
 * Pivot table computation.
 *
 * A pivot is stored as its definition (source range, row/column/value fields)
 * and the rendered grid is derived from it every time the workbook or the
 * definition changes, so a pivot can never go stale in the model. The same
 * definition drives the `.oswk` round trip, the editor overlay and the
 * materialised values the XLSX exporter writes.
 */
import { type Cell, type PivotTable, type Sheet, type Workbook } from "../../lib/office-types";
import { computeWorkbookValues } from "./cells";
import { asScalar, formatAddress, isError, parseRange, toText, type Scalar } from "./formula";
import {
  aggregateRecords,
  buildPivotHeader,
  distinctKeys,
  type PivotRecord,
  rowSignature,
  sortRowKeys,
} from "./pivot-core";

export interface PivotGrid {
  /** Header rows followed by body rows; written at the pivot's anchor. */
  grid: Scalar[][];
  /** Leading body columns that carry row-field labels (at least 1). */
  rowFieldCount: number;
  /** Number of leading header rows (1, or 2 when multiple value fields share column groups). */
  headerRowCount: number;
  /** True when a trailing Grand Total row was appended. */
  hasTotalRow: boolean;
  /** Starting column index of Grand Total summary columns, or null. */
  totalColStart: number | null;
}

/** The field names a source range offers, taken from its first row. */
export function pivotFields(workbook: Workbook, sourceSheet: string, source: string): string[] {
  const sheet = workbook.sheets.find((candidate) => candidate.name === sourceSheet);
  const parts = parseRange(source);
  if (!sheet || !parts) return [];
  const values = computeWorkbookValues(workbook);
  const fields: string[] = [];
  for (let col = parts.start.col; col <= parts.end.col; col += 1) {
    const value = values.get(`${sheet.name}!${formatAddress(parts.start.row, col)}`) ?? "";
    const label = toText(value).trim();
    fields.push(label === "" ? `Column ${col + 1}` : label);
  }
  return fields;
}

/** Unique non-empty text values for `field` inside `pivot`'s source range, sorted for slicer chips. */
export function pivotFieldUniqueValues(workbook: Workbook, pivot: PivotTable, field: string): string[] {
  const sheet = workbook.sheets.find((candidate) => candidate.name === pivot.sourceSheet);
  const parts = parseRange(pivot.source);
  if (!sheet || !parts) return [];
  const fields = pivotFields(workbook, pivot.sourceSheet, pivot.source);
  const index = fields.findIndex((candidate) => candidate.toUpperCase() === field.toUpperCase());
  if (index < 0) return [];
  const values = computeWorkbookValues(workbook);
  const seen = new Set<string>();
  for (let row = parts.start.row + 1; row <= parts.end.row; row += 1) {
    const raw = values.get(`${sheet.name}!${formatAddress(row, parts.start.col + index)}`) ?? "";
    const text = toText(raw).trim();
    if (text !== "") seen.add(text);
  }
  return [...seen].sort((a, b) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" }));
}

/**
 * Computes the pivot grid, or null when the definition cannot be read (the
 * source range is gone, the fields do not exist, nothing is configured).
 */
export function computePivot(workbook: Workbook, pivot: PivotTable): PivotGrid | null {
  const sheet: Sheet | undefined = workbook.sheets.find((candidate) => candidate.name === pivot.sourceSheet);
  const parts = parseRange(pivot.source);
  if (!sheet || !parts) return null;
  if (pivot.values.length === 0 || (pivot.rows.length === 0 && pivot.columns.length === 0)) return null;
  const fields = pivotFields(workbook, pivot.sourceSheet, pivot.source);
  if (fields.length === 0) return null;
  const indexOf = (field: string) => fields.findIndex((candidate) => candidate.toUpperCase() === field.toUpperCase());
  const valueIndexes = pivot.values.map((entry) => indexOf(entry.field));
  const rowIndexes = pivot.rows.map(indexOf);
  const columnIndexes = pivot.columns.map(indexOf);
  if ([...valueIndexes, ...rowIndexes, ...columnIndexes].some((index) => index < 0)) return null;

  const values = computeWorkbookValues(workbook);
  const cellAt = (row: number, col: number): Scalar => {
    const address = formatAddress(row, col);
    const cell: Cell | undefined = sheet.cells[address];
    if (!cell) return "";
    return values.get(`${sheet.name}!${address}`) ?? "";
  };
  const fieldText = (row: number, col: number): string => toText(cellAt(row, col)).trim();

  const records: PivotRecord[] = [];
  for (let row = parts.start.row + 1; row <= parts.end.row; row += 1) {
    const record: PivotRecord = {
      row: rowIndexes.map((col) => fieldText(row, parts.start.col + col)),
      column: columnIndexes.map((col) => fieldText(row, parts.start.col + col)),
      values: valueIndexes.map((col) => cellAt(row, parts.start.col + col)),
    };
    if (
      record.row.every((value) => value === "") &&
      record.column.every((value) => value === "") &&
      record.values.every((value) => toText(value) === "")
    ) {
      continue;
    }
    const keep = pivot.filters.every((filter) => {
      const index = indexOf(filter.field);
      if (index < 0 || filter.values.length === 0) return true;
      return filter.values.some(
        (value) => value.toUpperCase() === fieldText(row, parts.start.col + index).toUpperCase(),
      );
    });
    if (keep) records.push(record);
  }

  let rowKeys = distinctKeys(records.map((record) => record.row.map((value) => (value === "" ? "(blank)" : value))));
  if (pivot.rows.length > 0) {
    rowKeys = sortRowKeys(rowKeys, records, pivot.values[0].aggregation, pivot.sortBy);
  }
  const columnKeys =
    pivot.columns.length > 0
      ? distinctKeys(records.map((record) => record.column.map((value) => (value === "" ? "(blank)" : value))))
      : [[]];

  const valueCount = pivot.values.length;
  const labelCols = Math.max(pivot.rows.length, 1);
  const addRowTotals = Boolean(pivot.showRowTotals) && pivot.columns.length > 0;
  const addColTotals = Boolean(pivot.showColumnTotals) && pivot.rows.length > 0;

  const header = buildPivotHeader(pivot, columnKeys, addRowTotals);

  const body: Scalar[][] = [];
  for (const rowKey of rowKeys) {
    const line: Scalar[] = pivot.rows.length > 0 ? [...rowKey] : ["Total"];
    const rSig = rowSignature(rowKey);
    for (const columnKey of columnKeys) {
      const cSig = rowSignature(columnKey);
      const matching = records.filter(
        (record) => rowSignature(record.row) === rSig && rowSignature(record.column) === cSig,
      );
      for (let valueIndex = 0; valueIndex < valueCount; valueIndex += 1) {
        line.push(
          matching.length === 0 ? "" : aggregateRecords(matching, valueIndex, pivot.values[valueIndex].aggregation),
        );
      }
    }
    if (addRowTotals) {
      const rowRecords = records.filter((record) => rowSignature(record.row) === rSig);
      for (let valueIndex = 0; valueIndex < valueCount; valueIndex += 1) {
        line.push(
          rowRecords.length === 0 ? "" : aggregateRecords(rowRecords, valueIndex, pivot.values[valueIndex].aggregation),
        );
      }
    }
    body.push(line);
  }
  if (body.length === 0) return null;

  if (addColTotals) {
    const totalLine: Scalar[] = ["Grand Total", ...Array.from({ length: labelCols - 1 }, () => "")];
    for (const columnKey of columnKeys) {
      const cSig = rowSignature(columnKey);
      const colRecords = records.filter((record) => rowSignature(record.column) === cSig);
      for (let valueIndex = 0; valueIndex < valueCount; valueIndex += 1) {
        totalLine.push(
          colRecords.length === 0 ? "" : aggregateRecords(colRecords, valueIndex, pivot.values[valueIndex].aggregation),
        );
      }
    }
    if (addRowTotals) {
      for (let valueIndex = 0; valueIndex < valueCount; valueIndex += 1) {
        totalLine.push(
          records.length === 0 ? "" : aggregateRecords(records, valueIndex, pivot.values[valueIndex].aggregation),
        );
      }
    }
    body.push(totalLine);
  }

  return {
    grid: [...header, ...body],
    rowFieldCount: labelCols,
    headerRowCount: header.length,
    hasTotalRow: addColTotals,
    totalColStart: addRowTotals ? labelCols + columnKeys.length * valueCount : null,
  };
}

/** The pivot grid as plain values, ready to be written into cells. */
export function pivotValues(workbook: Workbook, pivot: PivotTable): Scalar[][] {
  return computePivot(workbook, pivot)?.grid ?? [];
}

/** A sane default definition over a source range. */
export function defaultPivot(
  workbook: Workbook,
  sourceSheet: string,
  source: string,
  anchor: string,
): PivotTable | null {
  const fields = pivotFields(workbook, sourceSheet, source);
  if (fields.length < 2) return null;
  const parts = parseRange(source);
  const values = computeWorkbookValues(workbook);
  const sheet = workbook.sheets.find((candidate) => candidate.name === sourceSheet);
  const numeric = new Set<string>();
  if (parts && sheet) {
    fields.forEach((field, index) => {
      for (let row = parts.start.row + 1; row <= Math.min(parts.end.row, parts.start.row + 20); row += 1) {
        const raw = values.get(`${sheet.name}!${formatAddress(row, parts.start.col + index)}`) ?? "";
        const text = toText(raw);
        if (text !== "" && !isError(raw) && Number.isFinite(Number(text))) {
          numeric.add(field);
          break;
        }
      }
    });
  }
  const numericFields = fields.filter((field) => numeric.has(field));
  const valueField = numericFields[numericFields.length - 1] ?? fields[fields.length - 1];
  const rowField =
    fields.find((field) => field !== valueField && !numeric.has(field)) ??
    fields.find((field) => field !== valueField) ??
    fields[0];
  return {
    id: `pivot-${Math.random().toString(36).slice(2, 10)}`,
    name: `Pivot${1}`,
    sourceSheet,
    source,
    rows: [rowField],
    columns: [],
    values: [{ field: valueField, aggregation: "sum" }],
    filters: [],
    anchor,
  };
}

export { asScalar };
