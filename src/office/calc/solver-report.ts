/**
 * Builds an Answer & Sensitivity Report worksheet summarizing a Calc Solver run.
 */
import { defaultCellStyle, newSheet, type Cell, type Sheet } from "../../lib/office-types";
import { formatAddress } from "./formula";
import type { SolverResult } from "./solver";
import type { SolverDialogParams } from "./ui/SolverDialog";

export interface SolverConstraintSummary {
  cell: string;
  op: "<=" | ">=" | "=";
  rhs: number;
  finalValue: number;
}

function textCell(value: string, bold = false): Cell {
  const style = defaultCellStyle();
  if (bold) style.bold = true;
  return {
    value: { kind: "text", value },
    formula: null,
    style,
    comment: null,
  };
}

function numCell(value: number): Cell {
  if (!Number.isFinite(value)) return textCell("NaN");
  return {
    value: { kind: "number", value },
    formula: null,
    style: defaultCellStyle(),
    comment: null,
  };
}

function constraintStatus(c: SolverConstraintSummary): { slack: number; status: string } {
  const tol = 1e-3;
  if (!Number.isFinite(c.finalValue)) return { slack: NaN, status: "Invalid" };
  if (c.op === "<=") {
    const slack = c.rhs - c.finalValue;
    return { slack, status: slack < -tol ? "Violated" : Math.abs(slack) <= tol ? "Binding" : "Not Binding" };
  }
  if (c.op === ">=") {
    const slack = c.finalValue - c.rhs;
    return { slack, status: slack < -tol ? "Violated" : Math.abs(slack) <= tol ? "Binding" : "Not Binding" };
  }
  const diff = Math.abs(c.finalValue - c.rhs);
  return { slack: c.rhs - c.finalValue, status: diff <= tol ? "Binding" : "Violated" };
}

/** Creates a structured Answer & Sensitivity Report sheet for a Solver run. */
export function buildSolverReportSheet(
  name: string,
  params: SolverDialogParams,
  result: SolverResult,
  initialObjective: number,
  initialVariables: Record<string, number>,
  constraints: SolverConstraintSummary[],
  gradients: Record<string, number>,
): Sheet {
  const sheet = newSheet(name);
  sheet.cells = {};
  let row = 0;
  const putRow = (cells: Cell[]) => {
    cells.forEach((cell, col) => {
      sheet.cells[formatAddress(row, col)] = cell;
    });
    row += 1;
  };

  putRow([textCell("Solver Answer & Sensitivity Report", true)]);
  putRow([textCell("Status"), textCell(result.converged ? "Converged" : (result.error ?? "Not Converged"))]);
  putRow([textCell("Goal"), textCell(params.goal)]);
  putRow([textCell("Iterations"), numCell(result.iterations)]);
  putRow([textCell("Max Violation"), numCell(result.maxViolation)]);
  row += 1;

  putRow([
    textCell("Objective Cell", true),
    textCell("Original Value", true),
    textCell("Final Value", true),
    textCell("Delta", true),
  ]);
  putRow([
    textCell(params.objectiveCell),
    numCell(initialObjective),
    numCell(result.objective),
    numCell(result.objective - initialObjective),
  ]);
  row += 1;

  putRow([
    textCell("Variable Cell", true),
    textCell("Original Value", true),
    textCell("Final Value", true),
    textCell("Min", true),
    textCell("Max", true),
    textCell("Sensitivity (dObj/dVar)", true),
  ]);
  for (const v of params.variables) {
    const addr = v.address.toUpperCase();
    const orig = initialVariables[addr] ?? 0;
    const fin = result.values[addr] ?? orig;
    const grad = gradients[addr];
    putRow([
      textCell(addr),
      numCell(orig),
      numCell(fin),
      v.min !== undefined ? numCell(v.min) : textCell("-"),
      v.max !== undefined ? numCell(v.max) : textCell("-"),
      grad !== undefined && Number.isFinite(grad) ? numCell(Number(grad.toFixed(6))) : textCell("-"),
    ]);
  }
  row += 1;

  putRow([
    textCell("Constraint Cell", true),
    textCell("Op", true),
    textCell("RHS", true),
    textCell("Final Value", true),
    textCell("Slack", true),
    textCell("Status", true),
  ]);
  for (const c of constraints) {
    const { slack, status } = constraintStatus(c);
    putRow([
      textCell(c.cell),
      textCell(c.op),
      numCell(c.rhs),
      numCell(c.finalValue),
      numCell(Number.isFinite(slack) ? Number(slack.toFixed(6)) : NaN),
      textCell(status),
    ]);
  }

  sheet.rowCount = Math.max(sheet.rowCount, row + 5);
  return sheet;
}
