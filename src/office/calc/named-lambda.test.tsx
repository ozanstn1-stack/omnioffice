import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { NamedRange } from "../../lib/office-types";
import { evaluateFormula } from "./formula";
import { NameManagerDialog } from "./ui/NameManagerDialog";

describe("Named LAMBDA evaluation & NameManagerDialog", () => {
  it("evaluates workbook-named LAMBDAs including recursion", () => {
    const names: Record<string, NamedRange> = {
      KDV_EKLE: { name: "KDV_EKLE", definition: "=LAMBDA(tutar, oran, tutar*(1+oran))", sheet: null },
      FACT: { name: "FACT", definition: "=LAMBDA(n, IF(n<=1, 1, n*FACT(n-1)))", sheet: null },
    };
    const ctx = {
      currentSheet: "Sheet1",
      sheetNames: ["Sheet1"],
      names,
      getValue: () => "",
    };
    expect(evaluateFormula("=KDV_EKLE(100, 0.2)", ctx)).toBeCloseTo(120, 8);
    expect(evaluateFormula("=FACT(5)", ctx)).toBe(120);
  });

  it("lets users define and test a LAMBDA inline in NameManagerDialog", () => {
    const onChange = vi.fn();
    render(
      <NameManagerDialog
        names={[{ name: "DOUBLE", definition: "=LAMBDA(x, x*2)", sheet: null }]}
        currentSheet="Sheet1"
        selection="A1:B2"
        onClose={vi.fn()}
        onChange={onChange}
      />,
    );
    expect(screen.getByTestId("name-manager-dialog")).toBeTruthy();
    expect(screen.getByDisplayValue("DOUBLE")).toBeTruthy();
    // Run inline LAMBDA test on DOUBLE(21)
    fireEvent.click(screen.getByRole("button", { name: /Test/i }));
    const argsInput = screen.getByPlaceholderText(/100, 0\.2|Args|args/i);
    fireEvent.change(argsInput, { target: { value: "21" } });
    fireEvent.click(screen.getByRole("button", { name: /Run/i }));
    expect(screen.getByTestId("lambda-test-output").textContent).toContain("42");
  });
});
