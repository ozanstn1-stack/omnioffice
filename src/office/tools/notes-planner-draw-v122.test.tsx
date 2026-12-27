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
  });
});
