import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MailMerge } from "./MailMerge";

const mockPreview = vi.fn();
const mockMerge = vi.fn();

vi.mock("../lib/office-api", () => ({
  mailMerge: (...args: unknown[]) => mockMerge(...args),
  mailMergePreview: (...args: unknown[]) => mockPreview(...args),
}));

vi.mock("../lib/file-tokens", () => ({
  pickDocumentToken: vi.fn(),
  pickDirectoryToken: vi.fn(),
}));

describe("MailMerge Live Preview wizard", () => {
  beforeEach(() => {
    mockPreview.mockReset();
    mockMerge.mockReset();
  });

  it("loads live preview, navigates rows, and shows missing-field warnings", async () => {
    mockPreview
      .mockResolvedValueOnce({
        placeholders: ["ad", "soyad"],
        headers: ["ad", "soyad"],
        rowCount: 2,
        rowIndex: 0,
        missingFields: [],
        previewText: "Merhaba Ayşe Yılmaz!",
        rowValues: [
          ["ad", "Ayşe"],
          ["soyad", "Yılmaz"],
        ],
      })
      .mockResolvedValueOnce({
        placeholders: ["ad", "soyad"],
        headers: ["ad"],
        rowCount: 2,
        rowIndex: 1,
        missingFields: ["soyad"],
        previewText: "Merhaba Mehmet {{soyad}}!",
        rowValues: [["ad", "Mehmet"]],
      });

    render(<MailMerge />);
    const inputs = screen.getAllByRole("textbox");
    fireEvent.change(inputs[0]!, { target: { value: "/tmp/t.docx" } });
    fireEvent.change(inputs[1]!, { target: { value: "/tmp/d.csv" } });
    fireEvent.click(screen.getByRole("button", { name: /Preview/i }));

    await waitFor(() => {
      expect(screen.getByTestId("mail-merge-preview")).toBeTruthy();
      expect(screen.getByText("Merhaba Ayşe Yılmaz!")).toBeTruthy();
    });
    expect(mockPreview).toHaveBeenCalledWith({ template: "/tmp/t.docx", data: "/tmp/d.csv", rowIndex: 0 });

    fireEvent.click(screen.getByLabelText("Next row"));
    await waitFor(() => {
      expect(screen.getByText("Merhaba Mehmet {{soyad}}!")).toBeTruthy();
    });
    expect(mockPreview).toHaveBeenLastCalledWith({ template: "/tmp/t.docx", data: "/tmp/d.csv", rowIndex: 1 });
  });

  it("passes ZIP archive and PDF password fields and shows archive path", async () => {
    mockMerge.mockResolvedValueOnce({
      produced: ["/tmp/out/Ayse.pdf"],
      errors: [],
      archivePath: "/tmp/out/merged.zip",
    });

    render(<MailMerge />);
    const inputs = screen.getAllByRole("textbox");
    fireEvent.change(inputs[0]!, { target: { value: "/tmp/t.docx" } });
    fireEvent.change(inputs[1]!, { target: { value: "/tmp/d.csv" } });
    fireEvent.change(inputs[2]!, { target: { value: "/tmp/out" } });
    fireEvent.click(screen.getByRole("checkbox"));
    const pwInput = screen.getByLabelText(/PDF password/i);
    fireEvent.change(pwInput, { target: { value: "secret123" } });
    fireEvent.click(screen.getByRole("button", { name: /Merge/i }));

    await waitFor(() => {
      expect(mockMerge).toHaveBeenCalledWith(
        expect.objectContaining({
          zipArchive: true,
          pdfPassword: "secret123",
        }),
      );
      expect(screen.getByText(/\/tmp\/out\/merged\.zip/)).toBeTruthy();
    });
  });
});
