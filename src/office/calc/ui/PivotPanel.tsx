/** The live pivot overlay rendered over the sheet at the pivot's anchor. */
import { useMemo, useState } from "react";
import { BarChart3, Pencil, RefreshCw, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { PivotTable, Sheet, Workbook } from "../../../lib/office-types";
import { isError } from "../formula";
import { computePivot, pivotFieldUniqueValues } from "../pivot";

/** The live pivot grid, rendered over the sheet at the pivot's anchor. */
export function PivotBox({
  pivot,
  sheet,
  workbook,
  x,
  y,
  onEdit,
  onCreateChart,
  onRemove,
  onChangeFilters,
}: {
  pivot: PivotTable;
  sheet: Sheet;
  workbook: Workbook;
  x: number;
  y: number;
  onEdit?: () => void;
  onCreateChart?: () => void;
  onRemove: () => void;
  onChangeFilters?: (filters: PivotTable["filters"]) => void;
}) {
  const t = useT();
  const [refreshToken, setRefreshToken] = useState(0);
  const slicerCandidates = useMemo(
    () => [...new Set([...pivot.rows, ...pivot.filters.map((f) => f.field)])],
    [pivot.filters, pivot.rows],
  );
  const [selectedSlicerField, setSelectedSlicerField] = useState("");
  const slicerField =
    selectedSlicerField && slicerCandidates.includes(selectedSlicerField)
      ? selectedSlicerField
      : (slicerCandidates[0] ?? "");
  const slicerValues = useMemo(
    () => (slicerField ? pivotFieldUniqueValues(workbook, pivot, slicerField) : []),
    [workbook, pivot, slicerField],
  );
  const activeValues = useMemo(() => {
    if (!slicerField) return [];
    return pivot.filters.find((f) => f.field.toUpperCase() === slicerField.toUpperCase())?.values ?? [];
  }, [pivot.filters, slicerField]);

  const toggleSlicerValue = (val: string) => {
    if (!onChangeFilters || !slicerField) return;
    const upper = val.toUpperCase();
    const exists = activeValues.some((v) => v.toUpperCase() === upper);
    const nextVals = exists ? activeValues.filter((v) => v.toUpperCase() !== upper) : [...activeValues, val];
    const others = pivot.filters.filter((f) => f.field.toUpperCase() !== slicerField.toUpperCase());
    onChangeFilters(nextVals.length > 0 ? [...others, { field: slicerField, values: nextVals }] : others);
  };

  const resetSlicer = () => {
    if (!onChangeFilters || !slicerField) return;
    onChangeFilters(pivot.filters.filter((f) => f.field.toUpperCase() !== slicerField.toUpperCase()));
  };

  // eslint-disable-next-line react-hooks/exhaustive-deps -- refreshToken forces explicit refresh; sheet keeps pivot live
  const result = useMemo(() => computePivot(workbook, pivot), [workbook, pivot, refreshToken, sheet]);
  return (
    <div className="pivot-box" style={{ left: x, top: y }}>
      <div className="chart-head">
        <strong>{pivot.name}</strong>
        <span className="spacer" />
        {onEdit ? (
          <button type="button" className="icon-btn" onClick={onEdit} title={t("calc.pivotEdit")}>
            <Pencil size={12} />
          </button>
        ) : null}
        {onCreateChart ? (
          <button
            type="button"
            className="icon-btn"
            data-testid="pivot-create-chart"
            onClick={onCreateChart}
            title={t("calc.pivotChart")}
          >
            <BarChart3 size={12} />
          </button>
        ) : null}
        <button
          type="button"
          className="icon-btn"
          onClick={() => setRefreshToken((value) => value + 1)}
          title={t("calc.pivotRefresh")}
        >
          <RefreshCw size={12} />
        </button>
        <button type="button" className="icon-btn" onClick={onRemove} title={t("common.delete")}>
          <Trash2 size={12} />
        </button>
      </div>
      {onChangeFilters && slicerField && slicerValues.length > 0 ? (
        <div
          className="row"
          data-testid="pivot-slicer"
          style={{ flexWrap: "wrap", gap: 4, padding: "4px 8px", borderBottom: "1px solid var(--border)" }}
        >
          {slicerCandidates.length > 1 ? (
            <select
              className="input"
              aria-label={t("calc.pivotSlicerField")}
              value={slicerField}
              onChange={(e) => setSelectedSlicerField(e.target.value)}
              style={{ fontSize: 11, padding: "1px 4px", height: 22 }}
            >
              {slicerCandidates.map((field) => (
                <option key={field} value={field}>
                  {field}
                </option>
              ))}
            </select>
          ) : (
            <span className="muted" style={{ fontSize: 11 }}>
              {slicerField}:
            </span>
          )}
          <button
            type="button"
            className={`btn ${activeValues.length === 0 ? "btn-primary" : "btn-soft"}`}
            style={{ fontSize: 10, padding: "1px 6px" }}
            onClick={resetSlicer}
          >
            {t("calc.pivotSlicerAll")}
          </button>
          {slicerValues.slice(0, 12).map((val) => {
            const active = activeValues.some((v) => v.toUpperCase() === val.toUpperCase());
            return (
              <button
                key={val}
                type="button"
                aria-pressed={active}
                className={`btn ${active ? "btn-primary" : "btn-soft"}`}
                style={{ fontSize: 10, padding: "1px 6px" }}
                onClick={() => toggleSlicerValue(val)}
              >
                {val}
              </button>
            );
          })}
        </div>
      ) : null}
      {result ? (
        <table className="pivot-grid">
          <tbody>
            {result.grid.map((line, rowIndex) => (
              <tr key={rowIndex}>
                {line.map((value, colIndex) => {
                  const isTotal =
                    (result.hasTotalRow && rowIndex === result.grid.length - 1) ||
                    (result.totalColStart !== null && colIndex >= result.totalColStart);
                  const isLabel = colIndex < result.rowFieldCount || rowIndex < result.headerRowCount;
                  const className = isTotal ? "is-total" : isLabel ? "is-label" : undefined;
                  return (
                    <td key={colIndex} className={className}>
                      {isError(value) ? value.code : value === "" ? "" : String(value)}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="muted" style={{ padding: "6px 10px" }}>
          {t("calc.pivotNeedsData")}
        </p>
      )}
    </div>
  );
}
