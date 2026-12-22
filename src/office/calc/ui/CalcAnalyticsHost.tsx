import { Suspense, lazy } from "react";
import type { Sheet, Sparkline, Workbook } from "../../../lib/office-types";
import { addressesInRange, parseAddress } from "../formula";
import { applyCellEdit, computeSheetValues } from "../cells";
import { solveGoalSeek } from "../goal-seek";
import type { WhatIfTable } from "../what-if";
import { SparklineCell } from "./SparklineCell";

const loadCalcDialogs = () => import("./CalcDialogsBundle");
const GoalSeekDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.GoalSeekDialog })));
const SparklineDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.SparklineDialog })));
const WhatIfDialog = lazy(() => loadCalcDialogs().then((m) => ({ default: m.WhatIfDialog })));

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
  defaultCell,
  defaultRange,
  workbook,
  sheet,
  sheetIndex,
  onCloseGoalSeek,
  onCloseSparkline,
  onCloseWhatIf,
  onWriteWhatIf,
  onApplyValue,
  onAddSparkline,
}: {
  goalSeekOpen: boolean;
  sparklineOpen: boolean;
  whatIfOpen?: boolean;
  defaultCell: string;
  defaultRange: string;
  workbook: Workbook;
  sheet: Sheet;
  sheetIndex: number;
  onCloseGoalSeek: () => void;
  onCloseSparkline: () => void;
  onCloseWhatIf?: () => void;
  onWriteWhatIf?: (anchorCell: string, table: WhatIfTable) => void;
  onApplyValue: (address: string, value: number) => void;
  onAddSparkline: (sparkline: Sparkline) => void;
}) {
  if (!goalSeekOpen && !sparklineOpen && !whatIfOpen) return null;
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
            const initialValue =
              currentCell?.value?.kind === "number"
                ? Number(currentCell.value.value)
                : Number(currentCell?.formula ? 0 : 0);
            return solveGoalSeek({
              initialValue: Number.isFinite(initialValue) ? initialValue : 0,
              targetValue,
              evaluate: (candidate) => {
                const nextWb = applyCellEdit(workbook, sheetIndex, changePos.row, changePos.col, String(candidate));
                const nextSheet = nextWb.sheets[sheetIndex] ?? sheet;
                const vals = computeSheetValues(nextWb, nextSheet);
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
    </Suspense>
  );
}
