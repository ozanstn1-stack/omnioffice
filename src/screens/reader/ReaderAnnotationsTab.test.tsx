import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ReaderAnnotationsTab } from "./ReaderAnnotationsTab";

const mockListAnnotations = vi.fn();
const mockOpenInWriter = vi.fn();

vi.mock("../../lib/typed-call", () => ({
  call: (fn: (c: { pdfListAnnotations: typeof mockListAnnotations }) => unknown) =>
    fn({ pdfListAnnotations: mockListAnnotations }),
}));

vi.mock("../../lib/i18n", () => ({
  useT: () => (key: string) => key,
}));

vi.mock("./reader-ai-export", () => ({
  openExcerptInWriter: (...args: unknown[]) => mockOpenInWriter(...args),
}));

describe("ReaderAnnotationsTab", () => {
  beforeEach(() => {
    mockListAnnotations.mockReset();
    mockOpenInWriter.mockReset();
  });

  it("loads, filters, jumps to page, and exports annotations to Writer", async () => {
    const onJumpToPage = vi.fn();
    const onNavigate = vi.fn();
    mockListAnnotations.mockResolvedValue([
      {
        page: 2,
        index: 0,
        kind: "highlight",
        x: 0,
        y: 0,
        w: 10,
        h: 10,
        text: "First highlight",
        color: "#ffeb3b",
        opacity: 1,
        lineWidthPt: 1,
        fontSizePt: 12,
        bold: false,
        strokes: [],
      },
      {
        page: 5,
        index: 1,
        kind: "note",
        x: 0,
        y: 0,
        w: 10,
        h: 10,
        text: "Review clause",
        color: "#ffeb3b",
        opacity: 1,
        lineWidthPt: 1,
        fontSizePt: 12,
        bold: false,
        strokes: [],
      },
    ]);

    render(<ReaderAnnotationsTab path="/docs/demo.pdf" onJumpToPage={onJumpToPage} onNavigate={onNavigate} />);

    await waitFor(() => {
      expect(screen.getByText("First highlight")).toBeInTheDocument();
      expect(screen.getByText("Review clause")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "reader.noteFilter.note" }));
    expect(screen.queryByText("First highlight")).not.toBeInTheDocument();
    expect(screen.getByText("Review clause")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Review clause"));
    expect(onJumpToPage).toHaveBeenCalledWith(5);

    fireEvent.click(screen.getByRole("button", { name: "reader.openInWriter" }));
    expect(mockOpenInWriter).toHaveBeenCalledWith(
      "/docs/demo.pdf",
      expect.stringContaining("Review clause"),
      1,
      onNavigate,
    );
  });
});
