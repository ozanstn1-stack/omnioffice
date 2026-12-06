/** The live pivot overlay rendered over the sheet at the pivot's anchor. */
import { useMemo, useState } from "react";
import { Pencil, RefreshCw, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { PivotTable, Sheet, Workbook } from "../../../lib/office-types";
import { isError } from "../formula";
import { computePivot } from "../pivot";

/** The live pivot grid, rendered over the sheet at the pivot's anchor. */
export function PivotBox({
  pivot,
  sheet,
  workbook,
  x,
  y,
  onEdit,
  onRemove,
}: {
  pivot: PivotTable;
  sheet: Sheet;
  workbook: Workbook;
  x: number;
  y: number;
  onEdit?: () => void;
  onRemove: () => void;
}) {
  const t = useT();
  const [refreshToken, setRefreshToken] = useState(0);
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
