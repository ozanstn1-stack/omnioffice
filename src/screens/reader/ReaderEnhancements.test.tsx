import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ReaderSignatureBanner } from "./ReaderSignatureBanner";
import { ReaderThumbnailsTab, loadReaderBookmarks } from "./ReaderThumbnailsTab";

const verifyMock = vi.fn();

vi.mock("../../lib/api", () => ({
  pdfVerifySignatures: (...args: unknown[]) => verifyMock(...args),
}));

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string, params?: Record<string, string | number>) =>
    params ? `${key}:${JSON.stringify(params)}` : key,
}));

describe("Reader enhancements (v12.1.0)", () => {
  beforeEach(() => {
    localStorage.clear();
    verifyMock.mockReset();
  });

  it("hides signature banner on unsigned PDFs", async () => {
    verifyMock.mockResolvedValue({ signatures: [], warnings: [] });
    const { container } = render(<ReaderSignatureBanner path="C:/a.pdf" onNavigate={vi.fn()} />);
    await waitFor(() => expect(verifyMock).toHaveBeenCalledWith("C:/a.pdf"));
    expect(container.textContent).toBe("");
  });

  it("shows valid signature banner and navigates to verify screen", async () => {
    verifyMock.mockResolvedValue({
      signatures: [{ modifiedAfterSigning: false, digestMatches: true, trust: "trusted" }],
      warnings: [],
    });
    const onNavigate = vi.fn();
    render(<ReaderSignatureBanner path="C:/signed.pdf" onNavigate={onNavigate} />);
    const btn = await screen.findByRole("button", { name: "reader.sigBannerInspect" });
    expect(screen.getByText(/reader\.sigBannerValid/)).toBeTruthy();
    fireEvent.click(btn);
    expect(onNavigate).toHaveBeenCalledWith("verify", { files: ["C:/signed.pdf"] });
  });

  it("toggles and persists local reader bookmarks", () => {
    const onJump = vi.fn();
    render(<ReaderThumbnailsTab path="C:/doc.pdf" pageCount={5} currentPage={3} onJumpToPage={onJump} />);
    fireEvent.click(screen.getByRole("button", { name: "reader.addBookmark" }));
    expect(loadReaderBookmarks("C:/doc.pdf", 5)).toEqual([{ page: 3, label: "common.page 3" }]);
    fireEvent.click(screen.getByRole("button", { name: "4" }));
    expect(onJump).toHaveBeenCalledWith(4);
  });
});
