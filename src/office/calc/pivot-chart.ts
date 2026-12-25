/** Builds a ChartPlacement directly from a computed PivotTable using cached categories and series values. */
import { uid, type ChartPlacement, type PivotTable, type Sheet, type Workbook } from "../../lib/office-types";
import { computePivot } from "./pivot";
import { isError, parseAddress, formatAddress, toText } from "./formula";

const PALETTE = ["#2563eb", "#059669", "#d97706", "#7c3aed", "#dc2626", "#0891b2"];

export function pivotToChartPlacement(
  pivot: PivotTable,
  workbook: Workbook,
  _sheet: Sheet,
  kind: "column" | "bar" | "line" | "pie" = "column",
): ChartPlacement | null {
  const result = computePivot(workbook, pivot);
  if (!result || result.grid.length <= result.headerRowCount) return null;

  const endRow = result.hasTotalRow ? result.grid.length - 1 : result.grid.length;
  const endCol = result.totalColStart !== null ? result.totalColStart : (result.grid[0]?.length ?? 0);
  if (endRow <= result.headerRowCount || endCol <= result.rowFieldCount) return null;

  const categories: string[] = [];
  for (let r = result.headerRowCount; r < endRow; r += 1) {
    const row = result.grid[r] ?? [];
    const label = row
      .slice(0, result.rowFieldCount)
      .map((cell) => (isError(cell) ? cell.code : toText(cell).trim()))
      .filter(Boolean)
      .join(" / ");
    categories.push(label || `Row ${r - result.headerRowCount + 1}`);
  }

  const series: Array<{ name: string; range: string; color: string | null }> = [];
  const seriesValuesCache: number[][] = [];
  for (let c = result.rowFieldCount; c < endCol; c += 1) {
    const headerParts: string[] = [];
    for (let hr = 0; hr < result.headerRowCount; hr += 1) {
      const cell = result.grid[hr]?.[c] ?? "";
      const txt = isError(cell) ? cell.code : toText(cell).trim();
      if (txt) headerParts.push(txt);
    }
    const vals: number[] = [];
    let hasNumeric = false;
    for (let r = result.headerRowCount; r < endRow; r += 1) {
      const cell = result.grid[r]?.[c] ?? 0;
      const n = typeof cell === "number" ? cell : isError(cell) ? 0 : Number(cell);
      if (Number.isFinite(n)) {
        if (n !== 0 || typeof cell === "number") hasNumeric = true;
        vals.push(n);
      } else {
        vals.push(0);
      }
    }
    if (!hasNumeric) continue;
    series.push({
      name: headerParts.join(" - ") || `Series ${series.length + 1}`,
      range: "",
      color: PALETTE[series.length % PALETTE.length]!,
    });
    seriesValuesCache.push(vals);
  }

  if (series.length === 0) return null;
  const anchorPos = parseAddress(pivot.anchor) ?? { row: 0, col: 0 };
  const targetAnchor = formatAddress(anchorPos.row, anchorPos.col + Math.max(2, endCol + 1));
  return {
    id: uid(),
    anchor: targetAnchor,
    widthPx: 420,
    heightPx: 270,
    chart: {
      kind,
      title: pivot.name || "Pivot Chart",
      categories: "",
      series,
      legend: series.length > 1 || kind === "pie",
      xTitle: "",
      yTitle: "",
      stacked: false,
      showLabels: false,
      categoriesCache: categories,
      seriesValuesCache,
    },
  };
}
