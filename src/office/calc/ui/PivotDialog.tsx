/** Dialog for configuring or editing a Calc pivot table. */
import { useState } from "react";
import { useT } from "../../../lib/i18n";
import type { PivotSortOrder, PivotTable, PivotValueField, Sheet, Workbook } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import { usedRange } from "../cells";
import { pivotFields } from "../pivot";

const AGGREGATIONS: PivotValueField["aggregation"][] = ["sum", "count", "countDistinct", "average", "min", "max"];

const SORT_OPTIONS: PivotSortOrder[] = ["label_asc", "label_desc", "value_desc", "value_asc"];

export interface PivotConfigDraft {
  rows: string[];
  columns: string[];
  values: PivotValueField[];
  filters: PivotTable["filters"];
  showRowTotals: boolean;
  showColumnTotals: boolean;
  sortBy: PivotSortOrder;
}

export function PivotDialog({
  workbook,
  sheet,
  initial,
  onClose,
  onApply,
}: {
  workbook: Workbook;
  sheet: Sheet;
  initial?: PivotTable | null;
  onClose: () => void;
  onApply: (config: PivotConfigDraft) => void;
}) {
  const t = useT();
  const source = initial?.source ?? usedRange(sheet);
  const sourceSheet = initial?.sourceSheet ?? sheet.name;
  const fields = pivotFields(workbook, sourceSheet, source);
  const [row, setRow] = useState(initial ? (initial.rows[0] ?? "") : (fields[0] ?? ""));
  const [subRow, setSubRow] = useState(initial?.rows[1] ?? "");
  const [column, setColumn] = useState(initial?.columns[0] ?? "");
  const [value, setValue] = useState(initial?.values[0]?.field ?? fields[fields.length - 1] ?? fields[0] ?? "");
  const [aggregation, setAggregation] = useState<PivotValueField["aggregation"]>(
    initial?.values[0]?.aggregation ?? "sum",
  );
  const [sortBy, setSortBy] = useState<PivotSortOrder>(initial?.sortBy ?? "label_asc");
  const [showRowTotals, setShowRowTotals] = useState(initial ? Boolean(initial.showRowTotals) : true);
  const [showColumnTotals, setShowColumnTotals] = useState(initial ? Boolean(initial.showColumnTotals) : true);

  const selectedRows = [row, subRow].filter((field, index, list) => field !== "" && list.indexOf(field) === index);
  const canApply = fields.length >= 2 && Boolean(value) && (selectedRows.length > 0 || column !== "");

  return (
    <Dialog title={initial ? t("calc.pivotEditTitle") : t("calc.pivotTable")} onClose={onClose}>
      <div className="stack">
        <p className="muted">
          {t("calc.pivotHint")} · {source}
        </p>
        <label className="field">
          <span>{t("calc.pivotRows")}</span>
          <select value={row} onChange={(event) => setRow(event.target.value)}>
            <option value="">—</option>
            {fields.map((field) => (
              <option key={field} value={field}>
                {field}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("calc.pivotRowsSub")}</span>
          <select value={subRow} onChange={(event) => setSubRow(event.target.value)}>
            <option value="">—</option>
            {fields
              .filter((field) => field !== row)
              .map((field) => (
                <option key={field} value={field}>
                  {field}
                </option>
              ))}
          </select>
        </label>
        <label className="field">
          <span>{t("calc.pivotColumns")}</span>
          <select value={column} onChange={(event) => setColumn(event.target.value)}>
            <option value="">—</option>
            {fields.map((field) => (
              <option key={field} value={field}>
                {field}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("calc.pivotValues")}</span>
          <select value={value} onChange={(event) => setValue(event.target.value)}>
            {fields.map((field) => (
              <option key={field} value={field}>
                {field}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("calc.pivotAggregation")}</span>
          <select
            value={aggregation}
            onChange={(event) => setAggregation(event.target.value as PivotValueField["aggregation"])}
          >
            {AGGREGATIONS.map((kind) => (
              <option key={kind} value={kind}>
                {t(`calc.agg_${kind}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t("calc.pivotSortBy")}</span>
          <select value={sortBy} onChange={(event) => setSortBy(event.target.value as PivotSortOrder)}>
            {SORT_OPTIONS.map((option) => (
              <option key={option} value={option}>
                {t(`calc.pivotSort_${option}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="check-row">
          <input type="checkbox" checked={showRowTotals} onChange={(event) => setShowRowTotals(event.target.checked)} />
          <span>{t("calc.pivotRowTotals")}</span>
        </label>
        <label className="check-row">
          <input
            type="checkbox"
            checked={showColumnTotals}
            onChange={(event) => setShowColumnTotals(event.target.checked)}
          />
          <span>{t("calc.pivotColTotals")}</span>
        </label>
        <button
          type="button"
          className="btn btn-primary"
          disabled={!canApply}
          onClick={() =>
            onApply({
              rows: selectedRows,
              columns: column ? [column] : [],
              values: value ? [{ field: value, aggregation }] : [],
              filters: initial?.filters ?? [],
              showRowTotals,
              showColumnTotals,
              sortBy,
            })
          }
        >
          {initial ? t("common.save") : t("calc.pivotInsert")}
        </button>
      </div>
    </Dialog>
  );
}
