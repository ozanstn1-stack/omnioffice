import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PdfFormBatchPanel } from "./PdfFormBatchPanel";

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string, params?: Record<string, string | number>) =>
    params ? `${key}:${JSON.stringify(params)}` : key,
}));

describe("PdfFormBatchPanel", () => {
  it("parses pasted CSV rows and updates the batch run button count", () => {
    render(<PdfFormBatchPanel />);
    const textarea = screen.getByRole("textbox");
    fireEvent.change(textarea, {
      target: { value: "full_name,city\nAyşe Yılmaz,Ankara\nMehmet Demir,İzmir" },
    });
    expect(screen.getByRole("button", { name: /forms\.batchRun:\{"count":2\}/ })).toBeTruthy();
  });
});
