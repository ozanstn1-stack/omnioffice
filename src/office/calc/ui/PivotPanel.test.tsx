import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { emptyCell, newSheet, newWorkbook, type Cell, type PivotTable, type Sheet } from "../../../lib/office-types";
import { PivotDialog } from "./PivotDialog";
import { PivotBox } from "./PivotPanel";

const cell = (val: string | number): Cell => ({
  ...emptyCell(),
  value: typeof val === "number" ? { kind: "number", value: val } : { kind: "text", value: val },
});

function sampleSheet(): Sheet {
  const sheet = newSheet("Data");
  sheet.cells = {
    A1: cell("Region"),
    B1: cell("Rep"),
    C1: cell("Sales"),
    A2: cell("North"),
    B2: cell("Ada"),
    C2: cell(100),
    A3: cell("North"),
    B3: cell("Ada"),
    C3: cell(50),
    A4: cell("South"),
    B4: cell("Bob"),
    C4: cell(200),
  };
  return sheet;
}

describe("Calc Pivot UI (Phase G2 Step 1)", () => {
  it("renders grand total cells with is-total and triggers onEdit", () => {
    const sheet = sampleSheet();
    const workbook = { ...newWorkbook(), sheets: [sheet] };
    const pivot: PivotTable = {
      id: "p1",
      name: "Pivot1",
      sourceSheet: "Data",
      source: "A1:C4",
      rows: ["Region"],
      columns: ["Rep"],
      values: [{ field: "Sales", aggregation: "sum" }],
      filters: [],
      anchor: "E1",
      showRowTotals: true,
      showColumnTotals: true,
    };
    const onEdit = vi.fn();
    const { container } = render(
      <PivotBox pivot={pivot} sheet={sheet} workbook={workbook} x={0} y={0} onEdit={onEdit} onRemove={vi.fn()} />,
    );
    expect(container.querySelectorAll("td.is-total").length).toBeGreaterThan(0);
    expect(container.querySelectorAll("td.is-label").length).toBeGreaterThan(0);
    fireEvent.click(screen.getByTitle("Edit pivot"));
    expect(onEdit).toHaveBeenCalledTimes(1);
  });

  it("inserts a new pivot with sub-row, countDistinct, sort order and totals", () => {
    const sheet = sampleSheet();
    const workbook = { ...newWorkbook(), sheets: [sheet] };
    const onApply = vi.fn();
    render(<PivotDialog workbook={workbook} sheet={sheet} onClose={vi.fn()} onApply={onApply} />);

    fireEvent.change(screen.getByLabelText("Secondary row field"), { target: { value: "Rep" } });
    fireEvent.change(screen.getByLabelText("Aggregation"), { target: { value: "countDistinct" } });
    fireEvent.change(screen.getByLabelText("Sort rows"), { target: { value: "value_desc" } });
    fireEvent.click(screen.getByRole("button", { name: "Insert pivot" }));

    expect(onApply).toHaveBeenCalledWith({
      rows: ["Region", "Rep"],
      columns: [],
      values: [{ field: "Sales", aggregation: "countDistinct" }],
      filters: [],
      showRowTotals: true,
      showColumnTotals: true,
      sortBy: "value_desc",
    });
  });

  it("pre-fills an existing pivot in edit mode and saves changes", () => {
    const sheet = sampleSheet();
    const workbook = { ...newWorkbook(), sheets: [sheet] };
    const existing: PivotTable = {
      id: "p-edit",
      name: "Pivot1",
      sourceSheet: "Data",
      source: "A1:C4",
      rows: ["Region"],
      columns: ["Rep"],
      values: [{ field: "Sales", aggregation: "average" }],
      filters: [],
      anchor: "E1",
      showRowTotals: false,
      showColumnTotals: true,
      sortBy: "label_desc",
    };
    const onApply = vi.fn();
    render(<PivotDialog workbook={workbook} sheet={sheet} initial={existing} onClose={vi.fn()} onApply={onApply} />);

    expect(screen.getByText("Edit pivot table")).toBeTruthy();
    const rowTotals = screen.getByLabelText("Show row grand totals") as HTMLInputElement;
    const colTotals = screen.getByLabelText("Show column grand totals") as HTMLInputElement;
    expect(rowTotals.checked).toBe(false);
    expect(colTotals.checked).toBe(true);

    fireEvent.click(rowTotals);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(onApply).toHaveBeenCalledWith({
      rows: ["Region"],
      columns: ["Rep"],
      values: [{ field: "Sales", aggregation: "average" }],
      filters: [],
      showRowTotals: true,
      showColumnTotals: true,
      sortBy: "label_desc",
    });
  });

  it("renders interactive slicer chips and toggles pivot filters", () => {
    const sheet = sampleSheet();
    const workbook = { ...newWorkbook(), sheets: [sheet] };
    const pivot: PivotTable = {
      id: "p-slicer",
      name: "Pivot1",
      sourceSheet: "Data",
      source: "A1:C4",
      rows: ["Region"],
      columns: ["Rep"],
      values: [{ field: "Sales", aggregation: "sum" }],
      filters: [],
      anchor: "E1",
      showRowTotals: true,
      showColumnTotals: true,
    };
    const onChangeFilters = vi.fn();
    render(
      <PivotBox
        pivot={pivot}
        sheet={sheet}
        workbook={workbook}
        x={0}
        y={0}
        onRemove={vi.fn()}
        onChangeFilters={onChangeFilters}
      />,
    );
    const slicer = screen.getByTestId("pivot-slicer");
    expect(slicer).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "North" }));
    expect(onChangeFilters).toHaveBeenCalledWith([{ field: "Region", values: ["North"] }]);
  });
});
