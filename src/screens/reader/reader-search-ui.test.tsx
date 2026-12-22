import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import en from "../../lib/i18n/en.json";

const tMap = en as Record<string, string>;

const invoke = vi.fn(
  async (command: string, payload?: { query?: string; matchCase?: boolean; page?: number }): Promise<unknown> => {
    switch (command) {
      case "app_info":
        return { version: "8.8.0", name: "OmniOffice" };
      case "engine_status":
        return { pdfium: true, qpdf: true, tesseract: true };
      case "load_settings":
        return { theme: "dark", language: "en" };
      case "load_recent":
      case "office_startup_files":
      case "office_take_launch_files":
        return [];
      case "file_sizes":
        return [2048];
      case "pdf_info":
        return {
          path: "C:/a.pdf",
          fileName: "a.pdf",
          fileSizeBytes: 2048,
          pageCount: 2,
          pdfVersion: "1.7",
          encrypted: false,
          hasTextLayer: true,
          metadata: {},
          pageGeometries: [
            { page: 1, width_pt: 500, height_pt: 700, display_width_pt: 500, display_height_pt: 700, rotation: 0 },
            { page: 2, width_pt: 500, height_pt: 700, display_width_pt: 500, display_height_pt: 700, rotation: 0 },
          ],
          imageCount: 0,
          title: "",
          author: "",
          producer: "",
          outline: [],
        };
      case "page_preview":
        return { dataUrl: "data:image/png;base64,iVBORw0KGgo=", width: 500, height: 700 };
      case "page_text":
        return "Alpha on page 1 and alpha again";
      case "pdf_list_text_runs":
      case "pdf_reader_text_runs":
        return [
          {
            page: 1,
            index: 0,
            text: "Alpha on page 1 and alpha again",
            font: "F1",
            fontSizePt: 12,
            x: 40,
            y: 620,
            widthPt: 220,
            renderMode: 0,
            editable: true,
            note: null,
          },
          {
            page: 2,
            index: 0,
            text: "alpha page two",
            font: "F1",
            fontSizePt: 12,
            x: 40,
            y: 620,
            widthPt: 110,
            renderMode: 0,
            editable: true,
            note: null,
          },
        ];
      case "search_document": {
        const caseSensitive = Boolean(payload?.matchCase);
        const q = payload?.query ?? "";
        if (q === "Alpha" && caseSensitive) {
          return {
            query: q,
            totalMatches: 1,
            pagesWithMatches: 1,
            truncated: false,
            matches: [{ page: 1, snippet: "Alpha on page 1" }],
          };
        }
        return {
          query: q,
          totalMatches: 3,
          pagesWithMatches: 2,
          truncated: false,
          matches: [
            { page: 1, snippet: "Alpha on page 1" },
            { page: 1, snippet: "and alpha again" },
            { page: 2, snippet: "alpha page two" },
          ],
        };
      }
      default:
        return null;
    }
  },
);

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...(args as [string])) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

import { Reader } from "../Reader";

if (typeof window.PointerEvent === "undefined") {
  window.PointerEvent = MouseEvent as unknown as typeof PointerEvent;
}

describe("Reader search highlights, navigation, themes, and rotation", () => {
  beforeEach(() => {
    invoke.mockClear();
    HTMLElement.prototype.scrollIntoView = vi.fn();
    HTMLElement.prototype.scrollTo = vi.fn();
  });

  it("highlights search matches on the PDF page, navigates next/prev, and toggles case sensitivity", async () => {
    const user = userEvent.setup();
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);

    const searchInput = await screen.findByPlaceholderText(tMap["reader.searchPlaceholder"]);
    const matchCaseBtn = await screen.findByRole("button", { name: tMap["reader.matchCase"] });

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("pdf_reader_text_runs", expect.objectContaining({ path: "C:/a.pdf" })),
    );

    await user.type(searchInput, "Alpha");
    await user.click(screen.getByRole("button", { name: tMap["reader.search"] }));

    await waitFor(() => {
      const hits = document.querySelectorAll<HTMLElement>('mark[data-reader-hit="true"]');
      expect(hits.length).toBeGreaterThanOrEqual(2);
      expect(hits[0]?.dataset.active).toBe("true");
    });

    expect(await screen.findByTestId("reader-match-counter")).toHaveTextContent("1 / 3");

    await user.click(await screen.findByRole("button", { name: tMap["reader.nextMatch"] }));
    await waitFor(() => {
      expect(screen.getByTestId("reader-match-counter")).toHaveTextContent("2 / 3");
      const hits = document.querySelectorAll<HTMLElement>('mark[data-reader-hit="true"]');
      expect(hits[1]?.dataset.active).toBe("true");
    });

    fireEvent.keyDown(window, { key: "F3", shiftKey: true });
    await waitFor(() => expect(screen.getByTestId("reader-match-counter")).toHaveTextContent("1 / 3"));

    await user.click(matchCaseBtn);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "search_document",
        expect.objectContaining({ query: "Alpha", matchCase: true }),
      ),
    );
    await waitFor(() => expect(screen.getByTestId("reader-match-counter")).toHaveTextContent("1 / 1"));
  });

  it("cycles reading themes and rotates the reader page view", async () => {
    const user = userEvent.setup();
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);

    const themeBtn = await screen.findByRole("button", { name: tMap["reader.themePaper"] });
    const rotateBtn = await screen.findByRole("button", { name: tMap["reader.rotateView"] });

    await waitFor(() => expect(document.querySelector('[data-page="1"]')).not.toBeNull());
    const stage = () => document.querySelector<HTMLElement>('[data-reader-stage="true"]')!;
    const pageCard = () => document.querySelector<HTMLElement>('[data-page="1"]')!;

    expect(stage().style.filter).toBe("");
    await user.click(themeBtn);
    await waitFor(() => expect(stage().style.filter).toContain("sepia"));
    await user.click(screen.getByRole("button", { name: tMap["reader.themeSepia"] }));
    await waitFor(() => expect(stage().style.filter).toContain("invert"));
    await user.click(screen.getByRole("button", { name: tMap["reader.themeNight"] }));
    await waitFor(() => expect(stage().style.filter).toBe(""));

    expect(pageCard().dataset.rotation).toBe("0");
    await user.click(rotateBtn);
    await waitFor(() => expect(pageCard().dataset.rotation).toBe("90"));
    expect(pageCard().style.transform).toContain("rotate(90deg)");
    await user.click(rotateBtn);
    await waitFor(() => expect(pageCard().dataset.rotation).toBe("180"));
  });

  it("toggles two-page spread mode and cover-page pairing on wide screens", async () => {
    window.localStorage.clear();
    const origClientWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 1100 });
    try {
      const user = userEvent.setup();
      render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);

      const spreadBtn = await screen.findByRole("button", { name: tMap["reader.layoutSpread"] });
      await user.click(spreadBtn);
      await waitFor(() => expect(document.querySelector('[data-spread-row="true"]')).toBeNull());
      const coverBtn = await screen.findByRole("button", { name: tMap["reader.coverAlone"] });
      await user.click(coverBtn);
      await waitFor(() => expect(document.querySelector('[data-spread-row="true"]')).not.toBeNull());
      expect(window.localStorage.getItem("omnioffice.reader.prefs.v1")).toContain('"layoutMode":"spread"');
    } finally {
      if (origClientWidth) Object.defineProperty(HTMLElement.prototype, "clientWidth", origClientWidth);
      else delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      window.localStorage.clear();
    }
  });

  it("saves quick highlight into a suggested copy while keeping signatures", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "suggest_output") return { path: "C:/a_highlighted.pdf", token: "tok_out" };
      if (command === "annotate_pdf") return { path: "C:/a_highlighted.pdf", pages: 2, bytesWritten: 4096 };
      return null;
    });
    const { saveQuickHighlight } = await import("./reader-highlight-save");
    const saved = await saveQuickHighlight({
      path: "C:/a.pdf",
      displayName: "a.pdf",
      geometries: [
        { page: 1, width_pt: 500, height_pt: 700, display_width_pt: 500, display_height_pt: 700, rotation: 0 },
      ],
      captured: {
        page: 1,
        pageRect: { left: 0, top: 0, width: 500, height: 700 },
        clientRects: [{ left: 50, top: 100, width: 120, height: 14 }],
      },
      color: "#FDE047",
    });
    expect(saved.savedName).toBe("a_highlighted.pdf");
    expect(saved.annotations).toHaveLength(1);
    expect(invoke).toHaveBeenCalledWith(
      "annotate_pdf",
      expect.objectContaining({
        request: expect.objectContaining({
          keepSignatures: true,
          output: { path: "tok_out", overwrite: "unique_name" },
        }),
      }),
    );
  });

  it("resumes from recent lastPage when reopening a document", async () => {
    const baseImpl = invoke.getMockImplementation();
    const { useRecent } = await import("../../lib/store");
    useRecent.setState({
      entries: [{ token: "C:/a.pdf", fileName: "a.pdf", tool: "reader", timestamp: 1700000000, lastPage: 2 }],
    });
    try {
      render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
      await waitFor(() => expect(document.querySelector('[data-page="2"]')).not.toBeNull());
      expect(await screen.findByText("2 / 2")).toBeInTheDocument();
    } finally {
      useRecent.setState({ entries: [] });
      if (baseImpl) invoke.mockImplementation(baseImpl);
    }
  });

  it("toggles between continuous scroll and single-page mode", async () => {
    window.localStorage.clear();
    const user = userEvent.setup();
    render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
    await waitFor(() => expect(document.querySelector('[data-page="1"]')).not.toBeNull());
    await waitFor(() => expect(document.querySelector('[data-page="2"]')).not.toBeNull());

    const toggle = await screen.findByTestId("reader-scroll-mode");
    expect(document.querySelector(".reader-scroll")?.getAttribute("data-scroll-mode")).toBe("continuous");

    await user.click(toggle);
    await waitFor(() => {
      expect(document.querySelector(".reader-scroll")?.getAttribute("data-scroll-mode")).toBe("paged");
      expect(document.querySelector('[data-page="1"]')).not.toBeNull();
      expect(document.querySelector('[data-page="2"]')).toBeNull();
    });
    expect(window.localStorage.getItem("omnioffice.reader.prefs.v1")).toContain('"scrollMode":"paged"');
    window.localStorage.clear();
  });
});
