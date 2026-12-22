/**
 * Calc What-If Analysis: Scenario Manager & 1D/2D Data Tables.
 * Non-mutating: evaluates scenarios and input tables against cloned edits.
 */
import type { Workbook } from "../../lib/office-types";
import { applyCellEdit, computeSheetValues } from "./cells";
import { parseAddress } from "./formula";

export interface ScenarioChange {
  address: string;
  value: number;
}

export interface Scenario {
  id: string;
  name: string;
  changingCells: ScenarioChange[];
}

export interface WhatIfTable {
  headers: string[];
  rows: (string | number)[][];
}

function readNumericOutput(workbook: Workbook, sheetIndex: number, address: string): string | number {
  const sheet = workbook.sheets[sheetIndex];
  if (!sheet) return "#REF!";
  const values = computeSheetValues(workbook, sheet);
  const raw = values.get(address.trim().toUpperCase());
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : "#NUM!";
  if (typeof raw === "string") return raw;
  if (raw && typeof raw === "object" && "code" in raw) return String((raw as { code: unknown }).code);
  return raw === undefined || raw === null ? "" : String(raw);
}

/** Evaluates multiple named scenarios without mutating `workbook`. */
export function evaluateScenarios(
  workbook: Workbook,
  sheetIndex: number,
  scenarios: readonly Scenario[],
  resultCells: readonly string[],
): WhatIfTable {
  const normalizedResults = resultCells.map((cell) => cell.trim().toUpperCase()).filter(Boolean);
  const headers = ["Result Cell", ...scenarios.map((s) => s.name)];
  const rows: (string | number)[][] = normalizedResults.map((resultCell) => {
    const row: (string | number)[] = [resultCell];
    for (const scenario of scenarios) {
      let nextWb = workbook;
      for (const change of scenario.changingCells) {
        const pos = parseAddress(change.address.trim().toUpperCase());
        if (pos) nextWb = applyCellEdit(nextWb, sheetIndex, pos.row, pos.col, String(change.value));
      }
      row.push(readNumericOutput(nextWb, sheetIndex, resultCell));
    }
    return row;
  });
  return { headers, rows };
}

/** Evaluates a 1D Data Table varying `inputCell` over `inputValues`. */
export function computeDataTable1D(
  workbook: Workbook,
  sheetIndex: number,
  formulaCell: string,
  inputCell: string,
  inputValues: readonly number[],
): WhatIfTable {
  const normFormula = formulaCell.trim().toUpperCase();
  const inputPos = parseAddress(inputCell.trim().toUpperCase());
  const rows: (string | number)[][] = inputValues.map((value) => {
    if (!inputPos) return [value, "#REF!"];
    const nextWb = applyCellEdit(workbook, sheetIndex, inputPos.row, inputPos.col, String(value));
    return [value, readNumericOutput(nextWb, sheetIndex, normFormula)];
  });
  return { headers: [inputCell.trim().toUpperCase(), normFormula], rows };
}

/** Evaluates a 2D Data Table varying `rowInputCell` and `colInputCell`. */
export function computeDataTable2D(
  workbook: Workbook,
  sheetIndex: number,
  formulaCell: string,
  rowInputCell: string,
  rowValues: readonly number[],
  colInputCell: string,
  colValues: readonly number[],
): WhatIfTable {
  const normFormula = formulaCell.trim().toUpperCase();
  const rowPos = parseAddress(rowInputCell.trim().toUpperCase());
  const colPos = parseAddress(colInputCell.trim().toUpperCase());
  const headers = [normFormula, ...colValues.map((v) => String(v))];
  const rows: (string | number)[][] = rowValues.map((rowVal) => {
    const row: (string | number)[] = [rowVal];
    for (const colVal of colValues) {
      if (!rowPos || !colPos) {
        row.push("#REF!");
        continue;
      }
      let nextWb = applyCellEdit(workbook, sheetIndex, rowPos.row, rowPos.col, String(rowVal));
      nextWb = applyCellEdit(nextWb, sheetIndex, colPos.row, colPos.col, String(colVal));
      row.push(readNumericOutput(nextWb, sheetIndex, normFormula));
    }
    return row;
  });
  return { headers, rows };
}
