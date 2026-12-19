import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { newTextDocument, defaultParaProps, defaultRun } from "../../lib/office-types";
import { SymbolPickerPopover } from "./panels/SymbolPickerPopover";
import { WriterStatsPopover, computeWriterStats } from "./panels/WriterStatsPopover";

describe("WriterStatsPopover and SymbolPickerPopover", () => {
  it("computes words, chars, paragraphs, sentences, and reading time including Turkish text", () => {
    const doc = newTextDocument("Rapor");
    doc.blocks = [
      {
        type: "paragraph",
        props: defaultParaProps(),
        runs: [defaultRun("Merhaba dünya! İkinci cümle burada.")],
      },
      {
        type: "paragraph",
        props: defaultParaProps(),
        runs: [defaultRun("Üçüncü paragraf tek satır.")],
      },
    ];
    const stats = computeWriterStats(doc);
    expect(stats.words).toBe(9);
    expect(stats.paragraphs).toBe(2);
    expect(stats.sentences).toBe(3);
    expect(stats.charsWithSpaces).toBe(
      "Merhaba dünya! İkinci cümle burada.".length + "Üçüncü paragraf tek satır.".length,
    );
    expect(stats.charsNoSpaces).toBeLessThan(stats.charsWithSpaces);
    expect(stats.readingMinutes).toBe(1);
  });

  it("renders document stats popover and emits picked symbol from categorized picker", async () => {
    const user = userEvent.setup();
    const doc = newTextDocument("Stats");
    doc.blocks = [{ type: "paragraph", props: defaultParaProps(), runs: [defaultRun("One two three.")] }];
    const onPick = vi.fn();
    const onClose = vi.fn();

    const { rerender } = render(<WriterStatsPopover document={doc} onClose={onClose} />);
    expect(screen.getByText("3")).toBeInTheDocument();

    rerender(<SymbolPickerPopover onPick={onPick} onClose={onClose} />);
    await user.click(screen.getByRole("button", { name: "§" }));
    expect(onPick).toHaveBeenCalledWith("§");
    expect(onClose).toHaveBeenCalled();
  });
});
