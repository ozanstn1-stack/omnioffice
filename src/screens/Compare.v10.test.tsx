import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Compare } from "./Compare";

const {
  mockComparePdfs,
  mockExportCompareReport,
  mockPickSaveToken,
  mockFileSizes,
  mockDisplayNames,
  mockOutputExists,
  mockEnsureDir,
  mockSuggestOutput,
  mockLogOperation,
} = vi.hoisted(() => ({
  mockComparePdfs: vi.fn(),
  mockExportCompareReport: vi.fn(),
  mockPickSaveToken: vi.fn(),
  mockFileSizes: vi.fn(),
  mockDisplayNames: vi.fn(),
  mockOutputExists: vi.fn(),
  mockEnsureDir: vi.fn(),
  mockSuggestOutput: vi.fn(),
  mockLogOperation: vi.fn(),
}));

vi.mock("../lib/api", async () => {
  const actual = await vi.importActual<typeof import("../lib/api")>("../lib/api");
  return {
    ...actual,
    comparePdfs: (...args: unknown[]) => mockComparePdfs(...args),
    exportCompareReport: (...args: unknown[]) => mockExportCompareReport(...args),
    fileSizes: (...args: unknown[]) => mockFileSizes(...args),
    outputExists: (...args: unknown[]) => mockOutputExists(...args),
    ensureDir: (...args: unknown[]) => mockEnsureDir(...args),
    suggestOutput: (...args: unknown[]) => mockSuggestOutput(...args),
    logOperation: (...args: unknown[]) => mockLogOperation(...args),
  };
});

vi.mock("../lib/file-tokens", async () => {
  const actual = await vi.importActual<typeof import("../lib/file-tokens")>("../lib/file-tokens");
  return {
    ...actual,
    pickSaveToken: (...args: unknown[]) => mockPickSaveToken(...args),
    displayNames: (...args: unknown[]) => mockDisplayNames(...args),
  };
});

vi.mock("../lib/mobile", () => ({
  isAndroid: () => false,
  pickAndroidSaveTarget: vi.fn(),
  publishOutputs: vi.fn(),
}));

describe("Compare v10.1.0 (PDF & Markdown export)", () => {
  beforeEach(() => {
    mockComparePdfs.mockReset().mockResolvedValue({
      leftPages: 2,
      rightPages: 2,
      removedPages: [],
      addedPages: [],
      textDifferences: [{ page: 1, kind: "changed", left: "100 TL", right: "200 TL" }],
      visualTruncated: false,
      visualDifferences: [],
      identical: false,
      warnings: [],
    });
    mockExportCompareReport.mockReset().mockResolvedValue("/out/v1_diff.pdf");
    mockPickSaveToken.mockReset().mockResolvedValue({ token: "/out/v1_diff.pdf", name: "v1_diff.pdf" });
    mockFileSizes.mockReset().mockResolvedValue([1024, 2048]);
    mockDisplayNames.mockReset().mockResolvedValue(["v1.pdf", "v2.pdf"]);
    mockOutputExists.mockReset().mockResolvedValue(false);
    mockEnsureDir.mockReset().mockResolvedValue(undefined);
    mockSuggestOutput.mockReset().mockResolvedValue("/out");
    mockLogOperation.mockReset().mockResolvedValue(undefined);
  });

  it("exports comparison report as Redline PDF and Markdown", async () => {
    render(<Compare initialFiles={["/docs/v1.pdf", "/docs/v2.pdf"]} dragging={false} />);

    await screen.findByText("v1.pdf");
    const runBtn = await screen.findByRole("button", { name: /^Compare$|^Karşılaştır$/i });
    await waitFor(() => expect(runBtn).not.toBeDisabled());
    fireEvent.click(runBtn);

    const pdfBtn = await screen.findByTestId("compare-export-pdf");
    fireEvent.click(pdfBtn);
    await waitFor(() => expect(mockExportCompareReport).toHaveBeenCalledTimes(1));
    expect(mockExportCompareReport.mock.calls[0]?.[0]).toMatchObject({
      format: "pdf",
      leftName: "v1.pdf",
      rightName: "v2.pdf",
      output: "/out/v1_diff.pdf",
    });

    mockPickSaveToken.mockResolvedValue({ token: "/out/v1_diff.md", name: "v1_diff.md" });
    mockExportCompareReport.mockResolvedValue("/out/v1_diff.md");
    fireEvent.click(screen.getByTestId("compare-export-md"));
    await waitFor(() => expect(mockExportCompareReport).toHaveBeenCalledTimes(2));
    expect(mockExportCompareReport.mock.calls[1]?.[0]).toMatchObject({
      format: "markdown",
      output: "/out/v1_diff.md",
    });
  });
});
