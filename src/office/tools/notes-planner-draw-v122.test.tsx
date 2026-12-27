import { describe, expect, it } from "vitest";
import { findBacklinks, parseNoteBlocks, toggleMarkdownCheckbox, tokenizeNoteInline } from "./notes-markdown";
import { exportTasksToIcs, nextRecurrenceDate, parseIcsTasks } from "./planner-ics";

describe("Notes 2.0 & Planner 2.0 helpers (v12.2.0)", () => {
  it("parses markdown safely without HTML injection, toggles checkboxes, and resolves backlinks", () => {
    const md = "# Başlık\n- [ ] Görev 1\nBkz [[Toplantı]] ve <script>alert(1)</script>";
    const blocks = parseNoteBlocks(md);
    expect(blocks[0]).toMatchObject({ kind: "heading", level: 1, text: "Başlık" });
    expect(blocks[1]).toMatchObject({ kind: "checkbox", checked: false });
    const toggled = toggleMarkdownCheckbox(md, 1);
    expect(toggled).toContain("- [x] Görev 1");
    const tokens = tokenizeNoteInline("Bkz [[Toplantı]] ve **önemli**");
    expect(tokens.some((t) => t.kind === "wikilink" && t.target === "Toplantı")).toBe(true);
    expect(tokens.some((t) => t.kind === "bold" && t.value === "önemli")).toBe(true);
    const backlinks = findBacklinks([{ id: "1", title: "Not A", body: md }], "toplantı");
    expect(backlinks.map((n) => n.id)).toEqual(["1"]);
  });

  it("round-trips RFC 5545 .ics tasks and computes next recurrence date", () => {
    const ics = exportTasksToIcs([
      { uid: "t1", title: "KDV Beyanı, Mart", dueDate: "2026-03-26", done: false, notes: "Satır1\nSatır2" },
    ]);
    expect(ics).toContain("BEGIN:VCALENDAR");
    const parsed = parseIcsTasks(ics);
    expect(parsed).toEqual([
      {
        uid: "t1@omnioffice.local",
        title: "KDV Beyanı, Mart",
        dueDate: "2026-03-26",
        done: false,
        notes: "Satır1\nSatır2",
      },
    ]);
    expect(nextRecurrenceDate("2026-03-26", "daily")).toBe("2026-03-27");
    expect(nextRecurrenceDate("2026-03-26", "weekly")).toBe("2026-04-02");
    expect(nextRecurrenceDate("2026-03-26", "monthly")).toBe("2026-04-26");
    expect(nextRecurrenceDate("2026-03-26", "none")).toBeNull();
    expect(nextRecurrenceDate("bad", "daily")).toBeNull();

    const vevent =
      "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Toplantı\r\nDTSTART:20260401\r\nSTATUS:COMPLETED\r\nEND:VEVENT\r\nEND:VCALENDAR";
    expect(parseIcsTasks(vevent)).toEqual([
      { uid: "ics-1", title: "Toplantı", dueDate: "2026-04-01", done: true, notes: undefined },
    ]);
    expect(exportTasksToIcs([{ uid: "no-date", title: "Skip", dueDate: "" }])).not.toContain("BEGIN:VTODO");
  });

  it("covers markdown bullet, quote, italic, code, and uncheck branches", () => {
    const md = "\n- Madde\n> Alıntı\n- [x] Bitti\n*italik* ve `kod` ve düz";
    const blocks = parseNoteBlocks(md);
    expect(blocks.map((b) => b.kind)).toEqual(["bullet", "quote", "checkbox", "paragraph"]);
    expect(toggleMarkdownCheckbox(md, 3)).toContain("- [ ] Bitti");
    expect(toggleMarkdownCheckbox(md, 99)).toBe(md);
    const tokens = tokenizeNoteInline("*italik* `kod` son");
    expect(tokens.map((t) => t.kind)).toEqual(["italic", "text", "code", "text"]);
    expect(findBacklinks([{ id: "1", title: "A", body: md }], "   ")).toEqual([]);
  });
});
