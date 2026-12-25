import type { RefObject, KeyboardEvent } from "react";
import { ChevronDown } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { PivotTable, Sheet, Workbook } from "../../../lib/office-types";
import { parseAddress } from "../formula";
import type { RowLayout } from "../row-layout";
import { computePageBreaks } from "../page-breaks";
import { ChartLayer } from "./ChartLayer";
import { applyChartPatch, type ChartPatch } from "../chart-drag";
import { PivotBox } from "./PivotPanel";
import { VisibleNotes } from "./NoteViews";

export interface CalcSheetOverlaysProps {
  sheet: Sheet;
  workbook: Workbook;
  rowLayout: RowLayout;
  gridZoom: number;
  columnX: (col: number) => number;
  defaultColWidth: number;
  headerHeight: number;
  showPageBreaks: boolean;
  totalWidthPx: number;
  totalHeightPx: number;
  updateSheet: (fn: (sheet: Sheet) => Sheet) => void;
  onEditPivot: (pivot: PivotTable) => void;
  onCreatePivotChart: (pivot: PivotTable) => void;
  listCell: { left: number; top: number; width: number; height: number; above: boolean } | null;
  listDropdownRef: RefObject<HTMLDivElement | null>;
  list: {
    id: string;
    open: boolean;
    index: number;
    show: () => void;
    close: () => void;
    dismiss: () => void;
    choose: (item: string) => void;
    highlight: (idx: number) => void;
    handleKey: (e: KeyboardEvent<HTMLDivElement>) => void;
  };
  activeListItems: string[];
}

export function CalcSheetOverlays({
  sheet,
  workbook,
  rowLayout,
  gridZoom,
  columnX,
  defaultColWidth,
  headerHeight,
  showPageBreaks,
  totalWidthPx,
  totalHeightPx,
  updateSheet,
  onEditPivot,
  onCreatePivotChart,
  listCell,
  listDropdownRef,
  list,
  activeListItems,
}: CalcSheetOverlaysProps) {
  const t = useT();
  const breaks = showPageBreaks
    ? computePageBreaks(
        sheet,
        Array.from({ length: Math.min(sheet.colCount, 200) }, (_, c) => columnX(c + 1)),
        Array.from({ length: Math.min(sheet.rowCount, 500) }, (_, r) => rowLayout.offsetOf(r + 1)),
        totalWidthPx,
        totalHeightPx,
      )
    : null;

  return (
    <>
      <ChartLayer
        sheet={sheet}
        workbook={workbook}
        rowLayout={rowLayout}
        zoom={gridZoom}
        onChange={(id, patch: ChartPatch) =>
          updateSheet((current) => ({ ...current, charts: applyChartPatch(current.charts, id, patch) }))
        }
      />
      <VisibleNotes
        cells={sheet.cells}
        place={(row, col) => ({
          left: columnX(col) + (sheet.colWidths[String(col)] ?? defaultColWidth),
          top: headerHeight + rowLayout.offsetOf(row),
        })}
      />
      {(sheet.pivotTables ?? []).map((pivot) => {
        const position = parseAddress(pivot.anchor) ?? { row: 0, col: 0 };
        return (
          <PivotBox
            key={pivot.id}
            pivot={pivot}
            sheet={sheet}
            workbook={workbook}
            x={columnX(position.col)}
            y={headerHeight + rowLayout.offsetOf(position.row)}
            onEdit={() => onEditPivot(pivot)}
            onCreateChart={() => onCreatePivotChart(pivot)}
            onChangeFilters={(filters) =>
              updateSheet((current) => ({
                ...current,
                pivotTables: (current.pivotTables ?? []).map((candidate) =>
                  candidate.id === pivot.id ? { ...candidate, filters } : candidate,
                ),
              }))
            }
            onRemove={() =>
              updateSheet((current) => ({
                ...current,
                pivotTables: (current.pivotTables ?? []).filter((candidate) => candidate.id !== pivot.id),
              }))
            }
          />
        );
      })}
      {breaks ? (
        <div
          aria-hidden
          data-testid="calc-page-breaks"
          style={{ position: "absolute", inset: 0, pointerEvents: "none", zIndex: 4 }}
        >
          {breaks.verticalPx.map((x) => (
            <div
              key={`v-${x}`}
              style={{
                position: "absolute",
                left: x,
                top: 0,
                bottom: 0,
                borderLeft: "2px dashed #3b82f6",
              }}
            />
          ))}
          {breaks.horizontalPx.map((y) => (
            <div
              key={`h-${y}`}
              style={{
                position: "absolute",
                top: headerHeight + y,
                left: 0,
                right: 0,
                borderTop: "2px dashed #3b82f6",
              }}
            />
          ))}
          {breaks.pages.slice(0, 24).map((p) => (
            <span
              key={p.label}
              style={{
                position: "absolute",
                left: p.left + 8,
                top: headerHeight + p.top + 4,
                fontSize: 10,
                fontWeight: 700,
                color: "#2563eb",
                background: "rgba(59,130,246,0.12)",
                padding: "1px 5px",
                borderRadius: 4,
              }}
            >
              {p.label}
            </span>
          ))}
        </div>
      ) : null}
      {listCell ? (
        <button
          type="button"
          className="calc-list-arrow"
          data-list-arrow=""
          tabIndex={-1}
          aria-label={t("calc.listShow")}
          aria-haspopup="listbox"
          aria-expanded={list.open}
          style={{ left: listCell.left + listCell.width, top: listCell.top, height: listCell.height }}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={() => (list.open ? list.close() : list.show())}
        >
          <ChevronDown size={13} />
        </button>
      ) : null}
      {listCell && list.open ? (
        <div
          ref={listDropdownRef}
          className="calc-list-popup"
          role="listbox"
          tabIndex={-1}
          aria-label={t("calc.listValues")}
          aria-activedescendant={`${list.id}-${list.index}`}
          style={{
            left: listCell.left,
            top: listCell.above ? listCell.top : listCell.top + listCell.height,
            minWidth: listCell.width,
            transform: listCell.above ? "translateY(-100%)" : undefined,
          }}
          onPointerDown={(event) => event.stopPropagation()}
          onKeyDown={list.handleKey}
          onClick={(event) => {
            const option = (event.target as HTMLElement).closest<HTMLElement>("[data-list-index]");
            if (option) list.choose(activeListItems[Number(option.dataset.listIndex)]);
          }}
          onBlur={(event) => {
            const next = event.relatedTarget as HTMLElement | null;
            if (next?.closest?.("[data-list-arrow]") || event.currentTarget.contains(next)) return;
            list.dismiss();
          }}
        >
          {activeListItems.map((item, index) => (
            <div
              key={item}
              id={`${list.id}-${index}`}
              role="option"
              tabIndex={-1}
              data-list-index={index}
              aria-selected={index === list.index}
              className={`calc-list-option${index === list.index ? " is-active" : ""}`}
              onMouseEnter={() => list.highlight(index)}
            >
              {item}
            </div>
          ))}
        </div>
      ) : null}
    </>
  );
}
