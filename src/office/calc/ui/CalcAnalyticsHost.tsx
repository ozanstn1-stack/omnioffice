import { Suspense, lazy } from "react";
import type { Sheet, Sparkline, Workbook } from "../../../lib/office-types";
import { addressesInRange, parseAddress } from "../formula";
import { applyCellEdit, computeSheetValues } from "../cells";
import type { ConsolidateResult } from "../consolidate";
import { solveGoalSeek } from "../goal-seek";
import { runSolver, type SolverResult } from "../solver";
import type { WhatIfTable } from "../what-if";
import type { SolverDialogParams } from "./SolverDialog";
import { SparklineCell } from "./SparklineCell";

const loadCalcDialogs = () => import("./CalcDialogsBundle");
const GoalSeekDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.GoalSeekDialog })));
const SparklineDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.SparklineDialog })));
const WhatIfDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.WhatIfDialog })));
const SolverDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.SolverDialog })));
const ConsolidateDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.ConsolidateDialog })));

export function renderCellSparkline(
  sheet: Sheet,
  address: string,
  computed: Map<string, unknown>,
  cellWidth: number,
  cellHeight: number,
) {
  const sp = sheet.sparklines?.find((item) => item.location.toUpperCase() === address.toUpperCase());
  if (!sp) return null;
  const values: number[] = [];
  for (const addr of addressesInRange(sp.range, 5000)) {
    const raw = computed.get(addr);
    const num = typeof raw === "number" ? raw : Number(raw);
    if (Number.isFinite(num)) values.push(num);
  }
  if (values.length === 0) return null;
  return (
    <SparklineCell
      values={values}
      kind={sp.kind}
      color={sp.color}
      negativeColor={sp.negativeColor}
      showMarkers={sp.showMarkers}
      width={Math.max(24, cellWidth - 6)}
      height={Math.max(12, cellHeight - 4)}
    />
  );
}

export function CalcAnalyticsDialogs({
  goalSeekOpen,
  sparklineOpen,
  whatIfOpen = false,
  solverOpen = false,
  consolidateOpen = false,
  defaultCell,
  defaultRange,
  workbook,
  sheet,
  sheetIndex,
  onCloseGoalSeek,
  onCloseSparkline,
  onCloseWhatIf,
  onCloseSolver,
  onCloseConsolidate,
  onWriteWhatIf,
  onApplyConsolidate,
  onApplyValue,
  onApplyValues,
  onAddSparkline,
}: {
  goalSeekOpen: boolean;
  sparklineOpen: boolean;
  whatIfOpen?: boolean;
  solverOpen?: boolean;
  consolidateOpen?: boolean;
  defaultCell: string;
  defaultRange: string;
  workbook: Workbook;
  sheet: Sheet;
  sheetIndex: number;
  onCloseGoalSeek: () => void;
  onCloseSparkline: () => void;
  onCloseWhatIf?: () => void;
  onCloseSolver?: () => void;
  onCloseConsolidate?: () => void;
  onWriteWhatIf?: (anchorCell: string, table: WhatIfTable) => void;
  onApplyConsolidate?: (result: ConsolidateResult, target: "newSheet" | "activeCell") => void;
  onApplyValue: (address: string, value: number) => void;
  onApplyValues?: (
    values: Record<string, number>,
    options?: { generateReport: boolean; params: SolverDialogParams; result: SolverResult },
  ) => void;
  onAddSparkline: (sparkline: Sparkline) => void;
}) {
  if (!goalSeekOpen && !sparklineOpen && !whatIfOpen && !solverOpen && !consolidateOpen) return null;
  const evalWithValues = (vars: Array<{ address: string }>, candidate: number[]) => {
    let nextWb = workbook;
    vars.forEach((v, i) => {
      const pos = parseAddress(v.address);
      if (pos) nextWb = applyCellEdit(nextWb, sheetIndex, pos.row, pos.col, String(candidate[i] ?? 0));
    });
    const nextSheet = nextWb.sheets[sheetIndex] ?? sheet;
    return computeSheetValues(nextWb, nextSheet);
  };
  return (
    <Suspense fallback={null}>
      {goalSeekOpen ? (
        <GoalSeekDialog
          defaultTargetCell={defaultCell}
          defaultChangingCell={defaultCell}
          onRun={(targetCell, targetValue, changingCell) => {
            const changePos = parseAddress(changingCell);
            if (!changePos) {
              return { converged: false, value: NaN, achieved: NaN, iterations: 0, error: "invalid_cell" };
            }
            const currentCell = sheet.cells[changingCell];
            const initialValue = currentCell?.value?.kind === "number" ? Number(currentCell.value.value) : 0;
            return solveGoalSeek({
              initialValue: Number.isFinite(initialValue) ? initialValue : 0,
              targetValue,
              evaluate: (candidate) => {
                const vals = evalWithValues([{ address: changingCell }], [candidate]);
                const out = vals.get(targetCell);
                return typeof out === "number" ? out : Number(out);
              },
            });
          }}
          onApply={onApplyValue}
          onClose={onCloseGoalSeek}
        />
      ) : null}
      {sparklineOpen ? (
        <SparklineDialog
          defaultLocation={defaultCell}
          defaultRange={defaultRange}
          onAdd={onAddSparkline}
          onClose={onCloseSparkline}
        />
      ) : null}
      {whatIfOpen && onCloseWhatIf && onWriteWhatIf ? (
        <WhatIfDialog
          workbook={workbook}
          sheetIndex={sheetIndex}
          defaultCell={defaultCell}
          onWriteTable={onWriteWhatIf}
          onClose={onCloseWhatIf}
        />
      ) : null}
      {solverOpen && onCloseSolver && onApplyValues ? (
        <SolverDialog
          defaultCell={defaultCell}
          onRun={(params) =>
            runSolver({
              goal: params.goal,
              targetValue: params.targetValue,
              variables: params.variables.map((v) => {
                const cell = sheet.cells[v.address];
                const initial = cell?.value?.kind === "number" ? Number(cell.value.value) : 0;
                return { address: v.address, initial: Number.isFinite(initial) ? initial : 0, min: v.min, max: v.max };
              }),
              evaluateObjective: (x) => {
                const out = evalWithValues(params.variables, x).get(params.objectiveCell);
                return typeof out === "number" ? out : Number(out);
              },
              constraints: params.constraints.map((c) => ({
                op: c.op,
                rhs: c.rhs,
                evaluate: (x) => {
                  const out = evalWithValues(params.variables, x).get(c.cell);
                  return typeof out === "number" ? out : Number(out);
                },
              })),
            })
          }
          onApply={onApplyValues}
          onClose={onCloseSolver}
        />
      ) : null}
      {consolidateOpen && onCloseConsolidate && onApplyConsolidate ? (
        <ConsolidateDialog
          workbook={workbook}
          currentSheet={sheet.name}
          defaultRange={defaultRange}
          onApply={onApplyConsolidate}
          onClose={onCloseConsolidate}
        />
      ) : null}
    </Suspense>
  );
}
