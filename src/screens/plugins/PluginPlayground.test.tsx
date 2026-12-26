import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PluginPlayground } from "./PluginPlayground";

describe("PluginPlayground", () => {
  it("loads the gallery, validates manifest edits live, and disables actions on invalid JSON", () => {
    render(<PluginPlayground onInstalled={vi.fn()} />);

    expect(screen.getByTestId("plugin-playground")).toBeTruthy();
    const manifestInput = screen.getByLabelText(/manifest/i) as HTMLTextAreaElement;
    expect(manifestInput.value).toContain("example.tr-text-polish");

    const runBtn = screen.getByRole("button", { name: /dry run|run/i }) as HTMLButtonElement;
    expect(runBtn.disabled).toBe(false);

    // Switch example.
    const invoiceBtn = screen.getByRole("button", { name: /invoice|fatura/i });
    fireEvent.click(invoiceBtn);
    expect(manifestInput.value).toContain("example.calc-invoice-audit");

    // Break manifest JSON -> dry run disables and validation error displays.
    fireEvent.change(manifestInput, { target: { value: "{ broken" } });
    expect(runBtn.disabled).toBe(true);
    expect(screen.getByText("Invalid")).toBeTruthy();
    expect(screen.getByText(/expected property name/i)).toBeTruthy();
  });
});
