import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Split } from "./Split";

const {
  mockSplitPdf,
  mockPdfInfo,
  mockFileSizes,
  mockDisplayNames,
  mockOutputExists,
  mockEnsureDir,
  mockSuggestOutput,
  mockLogOperation,
} = vi.hoisted(() => ({
  mockSplitPdf: vi.fn(),
  mockPdfInfo: vi.fn(),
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
    splitPdf: (...args: unknown[]) => mockSplitPdf(...args),
    pdfInfo: (...args: unknown[]) => mockPdfInfo(...args),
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
    displayNames: (...args: unknown[]) => mockDisplayNames(...args),
  };
});

describe("Split v10.1.0 (size & bookmarks)", () => {
  beforeEach(() => {
    mockSplitPdf.mockReset().mockResolvedValue({ parts: [{ path: "/out/part1.pdf", first_page: 1, last_page: 3 }] });
    mockPdfInfo.mockReset().mockResolvedValue({
      pageCount: 6,
      title: "Test",
      encrypted: false,
      pageGeometries: [],
      outline: [],
      hasTextLayer: true,
      pdfVersion: "1.7",
      fileSizeBytes: 10 * 1024 * 1024,
      imageCount: 0,
    });
    mockFileSizes.mockReset().mockResolvedValue([10 * 1024 * 1024]);
    mockDisplayNames.mockReset().mockResolvedValue(["big.pdf"]);
    mockOutputExists.mockReset().mockResolvedValue(false);
    mockEnsureDir.mockReset().mockResolvedValue(undefined);
    mockSuggestOutput.mockReset().mockResolvedValue("/out");
    mockLogOperation.mockReset().mockResolvedValue(undefined);
  });

  it("submits max_size_bytes preset (UYAP 5 MB) and bookmark level mode", async () => {
    render(<Split initialFiles={["/docs/big.pdf"]} dragging={false} />);

    await screen.findByText("big.pdf");
    const maxSizeTab = await screen.findByText(/Max size|Maks\. boyut/i);
    fireEvent.click(maxSizeTab);
    fireEvent.click(screen.getByTestId("split-preset-10"));
    fireEvent.click(screen.getByTestId("split-preset-5"));

    const runBtn = screen.getByRole("button", { name: /^Split PDF$/i });
    await waitFor(() => expect(runBtn).not.toBeDisabled());
    fireEvent.click(runBtn);
    await waitFor(() => expect(mockSplitPdf).toHaveBeenCalledTimes(1));
    expect(mockSplitPdf.mock.calls[0]?.[1]).toEqual({ mode: "max_size_bytes", max_bytes: 5 * 1024 * 1024 });

    const bmTab = screen.getByText(/Bookmarks|Yer imleri/i);
    fireEvent.click(bmTab);
    fireEvent.change(screen.getByTestId("split-bookmark-level"), { target: { value: "2" } });
    fireEvent.click(runBtn);
    await waitFor(() => expect(mockSplitPdf).toHaveBeenCalledTimes(2));
    expect(mockSplitPdf.mock.calls[1]?.[1]).toEqual({ mode: "by_bookmarks", max_level: 2 });
  });
});
