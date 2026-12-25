import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { BookletPosterPanel } from "./BookletPosterPanel";
import type { ToolSession } from "../../lib/useTool";
import en from "../../lib/i18n/en.json";

const { mockBooklet, mockPoster } = vi.hoisted(() => ({
  mockBooklet: vi.fn().mockResolvedValue({ path: "/tmp/out-booklet.pdf", pageCount: 2 }),
  mockPoster: vi.fn().mockResolvedValue({ path: "/tmp/out-poster.pdf", pageCount: 4 }),
}));

vi.mock("../../lib/api", () => ({
  pdfBooklet: mockBooklet,
  pdfPoster: mockPoster,
}));

vi.mock("../../components/files", () => ({
  OutputBar: ({ runLabel, onRun, disabled }: { runLabel: string; onRun: () => void; disabled: boolean }) => (
    <button type="button" disabled={disabled} onClick={onRun}>
      {runLabel}
    </button>
  ),
  ResultCard: ({ result }: { result: { path: string } }) => <div>{result.path}</div>,
}));

function fakeSession(): ToolSession {
  return {
    primary: { path: "/tmp/doc.pdf", name: "doc.pdf", sizeBytes: 1024 },
    password: "",
    outputSpec: (overwrite: "ask" | "replace" | "rename") => ({ path: "/tmp/out.pdf", overwrite }),
    result: null,
    resetResult: vi.fn(),
    run: vi.fn(async (fn: (jobId: string, overwrite: "ask" | "replace" | "rename") => Promise<unknown>) => {
      await fn("job-1", "replace");
    }),
  } as unknown as ToolSession;
}

describe("BookletPosterPanel", () => {
  it("renders booklet options with RTL toggle and invokes pdfBooklet", async () => {
    const session = fakeSession();
    render(<BookletPosterPanel mode="booklet" session={session} />);
    const rtl = screen.getByLabelText(en["pageTools.bookletRtl"]);
    fireEvent.click(rtl);
    fireEvent.click(screen.getByText(en["pageTools.applyBooklet"]));
    await waitFor(() => {
      expect(mockBooklet).toHaveBeenCalledWith(
        "/tmp/doc.pdf",
        { path: "/tmp/out.pdf", overwrite: "replace" },
        expect.objectContaining({ rtl: true, pageSize: "a4" }),
        "job-1",
        undefined,
      );
    });
  });

  it("renders poster grid options and invokes pdfPoster", async () => {
    const session = fakeSession();
    render(<BookletPosterPanel mode="poster" session={session} />);
    fireEvent.click(screen.getByText(en["pageTools.applyPoster"]));
    await waitFor(() => {
      expect(mockPoster).toHaveBeenCalledWith(
        "/tmp/doc.pdf",
        { path: "/tmp/out.pdf", overwrite: "replace" },
        expect.objectContaining({ cols: 2, rows: 2, overlapPt: 18, cutMarks: true }),
        "job-1",
        undefined,
      );
    });
  });
});
