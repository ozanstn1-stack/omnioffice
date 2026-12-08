import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fireEvent, render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ReaderTextLayer } from "./ReaderTextLayer";
import { readContainerSelection } from "./ReaderSelectionBar";
import { useReaderImmersive } from "./immersive";

const invoke = vi.fn(async (command: string) => {
  switch (command) {
    case "app_info":
      return { version: "8.8.1", name: "OmniOffice" };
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
        pageCount: 1,
        pdfVersion: "1.7",
        encrypted: false,
        hasTextLayer: true,
        metadata: {},
        pageGeometries: [
          { page: 1, width_pt: 500, height_pt: 700, display_width_pt: 500, display_height_pt: 700, rotation: 0 },
        ],
        imageCount: 0,
        title: "",
        author: "",
        producer: "",
        outline: [],
      };
    case "page_preview":
      return { dataUrl: "data:image/png;base64,iVBORw0KGgo=", width: 500, height: 700 };
    case "pdf_reader_text_runs":
      return [
        {
          page: 1,
          index: 0,
          text: "Merhaba dünya",
          font: null,
          fontSizePt: 12,
          x: 40,
          y: 620,
          widthPt: 100,
          renderMode: 0,
          editable: false,
          note: null,
        },
      ];
    default:
      return null;
  }
});

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...(args as [string])) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

import { Reader } from "../Reader";

if (typeof window.PointerEvent === "undefined") {
  window.PointerEvent = MouseEvent as unknown as typeof PointerEvent;
}

describe("Reader text layer transparency, width scaling, and Android touch selection", () => {
  beforeEach(() => {
    invoke.mockClear();
    window.getSelection()?.removeAllRanges();
    useReaderImmersive.getState().set(false);
    useReaderImmersive.getState().setFocus(false);
    HTMLElement.prototype.scrollIntoView = vi.fn();
    HTMLElement.prototype.scrollTo = vi.fn();
  });

  it("renders reader-text-layer spans with scaleX fit and no inline opaque color override", () => {
    const getContextSpy = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
      () =>
        ({
          font: "",
          measureText: () => ({ width: 200 }),
        }) as unknown as CanvasRenderingContext2D,
    );
    try {
      const { container } = render(
        <ReaderTextLayer
          runs={[
            {
              page: 1,
              index: 0,
              text: "Merhaba dünya",
              font: null,
              fontSizePt: 12,
              x: 50,
              y: 600,
              widthPt: 100,
              renderMode: 0,
              editable: false,
              note: null,
            },
          ]}
          geometry={{
            page: 1,
            width_pt: 500,
            height_pt: 700,
            display_width_pt: 500,
            display_height_pt: 700,
            rotation: 0,
          }}
          width={500}
        />,
      );
      const layer = container.querySelector<HTMLElement>(".reader-text-layer");
      const span = container.querySelector<HTMLElement>(".reader-text-span");
      expect(layer).not.toBeNull();
      expect(span).not.toBeNull();
      expect(span?.style.transform).toBe("scaleX(0.5)");
      expect(span?.style.color).toBe("");
    } finally {
      getContextSpy.mockRestore();
    }
  });

  it("keeps ::selection transparent inside .reader-text-layer in styles.css", () => {
    const css = readFileSync(resolve(process.cwd(), "src/styles.css"), "utf8");
    const idx = css.indexOf(".reader-text-layer ::selection");
    expect(idx).toBeGreaterThan(-1);
    const block = css.slice(idx, css.indexOf("}", idx));
    expect(block).toContain("color: transparent");
    expect(block).toContain("-webkit-text-fill-color: transparent");
  });

  it("preserves multi-line breaks while collapsing repeated inline whitespace in readContainerSelection", () => {
    const host = document.createElement("div");
    host.innerHTML = "<p>Birinci   satır\r\nİkinci   satır\n\n\n\nÜçüncü</p>";
    document.body.appendChild(host);
    try {
      const range = document.createRange();
      range.selectNodeContents(host);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
      const info = readContainerSelection(host);
      expect(info?.text).toBe("Birinci satır\nİkinci satır\n\nÜçüncü");
    } finally {
      document.body.removeChild(host);
    }
  });

  it("does not toggle immersive mode on touch tap while a text selection is active", async () => {
    const origMatchMedia = window.matchMedia;
    window.matchMedia = vi.fn().mockImplementation((q: string) => ({
      matches: q.includes("pointer: coarse"),
      media: q,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    }));
    try {
      render(<Reader initialFiles={["C:/a.pdf"]} dragging={false} />);
      await waitFor(() => expect(document.querySelector(".reader-text-span")).not.toBeNull());
      const span = document.querySelector<HTMLElement>(".reader-text-span")!;
      const scroller = document.querySelector<HTMLElement>(".reader-scroll")!;

      const tap = () => {
        for (const type of ["pointerdown", "pointerup"]) {
          const ev = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: 120, clientY: 120 });
          Object.defineProperty(ev, "pointerId", { value: 7 });
          Object.defineProperty(ev, "pointerType", { value: "touch" });
          fireEvent(scroller, ev);
        }
      };

      const range = document.createRange();
      range.selectNodeContents(span);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);

      tap();
      await new Promise((resolve) => setTimeout(resolve, 380));
      expect(useReaderImmersive.getState().immersive).toBe(false);

      selection?.removeAllRanges();
      tap();
      await waitFor(() => expect(useReaderImmersive.getState().immersive).toBe(true));
    } finally {
      window.matchMedia = origMatchMedia;
    }
  });
});
