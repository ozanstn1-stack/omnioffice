import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { BatchVerifyPanel, formatBatchCsv, formatBatchMarkdown } from "./BatchVerifyPanel";
import type { BatchVerifyEntry } from "../../lib/api";
import en from "../../lib/i18n/en.json";

const mockEntries: BatchVerifyEntry[] = [
  {
    path: "/tmp/a.pdf",
    fileName: "a.pdf",
    format: "pdf",
    verdict: "valid",
    signatureCount: 1,
    validCount: 1,
    trustedCount: 1,
    signerSummary: "CN=Avukat A",
    warnings: [],
    error: null,
  },
  {
    path: "/tmp/b.udf",
    fileName: "b.udf",
    format: "udf",
    verdict: "modified",
    signatureCount: 1,
    validCount: 0,
    trustedCount: 0,
    signerSummary: "CN=Avukat B",
    warnings: [],
    error: null,
  },
];

const { mockPickDocs, mockBatch } = vi.hoisted(() => ({
  mockPickDocs: vi.fn(),
  mockBatch: vi.fn(),
}));

vi.mock("../../lib/file-tokens", () => ({
  pickDocumentTokens: mockPickDocs,
  pickSaveToken: vi.fn(),
}));

vi.mock("../../lib/mobile", () => ({
  isAndroid: () => false,
  pickAndroidFilesWithMime: vi.fn(),
}));

vi.mock("../../lib/api", () => ({
  pdfVerifyBatch: mockBatch,
  toAppError: (err: unknown) => ({ message: String(err) }),
}));

describe("BatchVerifyPanel", () => {
  it("formats CSV and Markdown cleanly with escaping", () => {
    const csv = formatBatchCsv([{ ...mockEntries[0], signerSummary: 'CN="Test, One"' }, mockEntries[1]]);
    expect(csv).toContain('"CN=""Test, One"""');
    expect(csv).toContain("b.udf,udf,modified,1,0,0,CN=Avukat B,");

    const md = formatBatchMarkdown(mockEntries);
    expect(md).toContain("| a.pdf | pdf | valid | 1 | 1 | 1 | CN=Avukat A |  |");
    expect(md).toContain("| b.udf | udf | modified | 1 | 0 | 0 | CN=Avukat B |  |");
  });

  it("audits selected files and filters table rows by verdict", async () => {
    mockPickDocs.mockResolvedValue([
      { token: "/tmp/a.pdf", name: "a.pdf" },
      { token: "/tmp/b.udf", name: "b.udf" },
    ]);
    mockBatch.mockResolvedValue(mockEntries);
    render(<BatchVerifyPanel />);
    fireEvent.click(screen.getByText(en["verify.batchPick"]));
    await waitFor(() => {
      expect(screen.getByText("a.pdf")).toBeTruthy();
      expect(screen.getByText("b.udf")).toBeTruthy();
    });
    fireEvent.click(screen.getByText(`${en["verify.batchFilter.modified"]} (1)`));
    expect(screen.queryByText("a.pdf")).toBeNull();
    expect(screen.getByText("b.udf")).toBeTruthy();
  });
});
