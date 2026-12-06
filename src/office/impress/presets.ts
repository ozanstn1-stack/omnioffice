/** Quick text colours, theme presets, slide layouts and outline builders for Impress. */
import { uid, type Deck, type Slide, type SlideObject } from "../../lib/office-types";
import type { AiOutlineSlide } from "../../lib/types";
import type { Theme } from "./shared";

/** Quick text colours offered by the frame editing toolbar. */
export const TEXT_COLORS = ["#111827", "#DC2626", "#EA580C", "#16A34A", "#2563EB", "#7C3AED", "#DB2777", "#64748B"];

export const THEMES: Theme[] = [
  {
    id: "minimal",
    name: "Minimal",
    background: "#FFFFFF",
    title: "Segoe UI",
    body: "Segoe UI",
    accent: "#2563EB",
    titleColor: "#111827",
    bodyColor: "#334155",
  },
  {
    id: "business",
    name: "Business",
    background: "#F8FAFC",
    title: "Segoe UI",
    body: "Segoe UI",
    accent: "#1D4ED8",
    titleColor: "#0F172A",
    bodyColor: "#334155",
  },
  {
    id: "dark",
    name: "Dark",
    background: "#0F172A",
    title: "Segoe UI",
    body: "Segoe UI",
    accent: "#60A5FA",
    titleColor: "#F8FAFC",
    bodyColor: "#CBD5E1",
  },
  {
    id: "modern",
    name: "Modern",
    background: "#FFFFFF",
    title: "Segoe UI",
    body: "Segoe UI",
    accent: "#14B8A6",
    titleColor: "#0B1220",
    bodyColor: "#334155",
  },
  {
    id: "education",
    name: "Education",
    background: "#FFFDF5",
    title: "Georgia",
    body: "Georgia",
    accent: "#B45309",
    titleColor: "#1E293B",
    bodyColor: "#44403C",
  },
  {
    id: "simple",
    name: "Simple",
    background: "#FFFFFF",
    title: "Arial",
    body: "Arial",
    accent: "#444444",
    titleColor: "#111111",
    bodyColor: "#444444",
  },
];

export function textObject(
  text: string,
  x: number,
  y: number,
  w: number,
  h: number,
  size: number,
  align: string,
): SlideObject {
  return {
    id: uid(),
    kind: "text",
    x,
    y,
    w,
    h,
    rotation: 0,
    z: 1,
    text: {
      paragraphs: [
        {
          text,
          level: 0,
          bold: size >= 30,
          italic: false,
          underline: false,
          sizePt: size,
          color: null,
          align,
          bullet: false,
          runs: [],
        },
      ],
      valign: "top",
      font: null,
      sizePt: size,
      color: null,
      align,
    },
    image: null,
    style: null,
    line: null,
    table: null,
    chart: null,
    groupId: null,
    name: "Text",
  };
}

export function bulletObject(text: string, x: number, y: number, w: number, h: number): SlideObject {
  const object = textObject(text, x, y, w, h, 20, "left");
  object.text!.paragraphs[0].bullet = true;
  object.name = "Bullets";
  return object;
}

export const LAYOUTS: Array<{ id: string; name: string; build: (deck: Deck) => SlideObject[] }> = [
  {
    id: "title",
    name: "Title",
    build: () => [textObject("Click to add a title", 120, 200, 720, 120, 40, "center")],
  },
  {
    id: "titleContent",
    name: "Title + content",
    build: () => [
      textObject("Click to add a title", 80, 60, 800, 80, 32, "left"),
      bulletObject("Click to add text", 80, 180, 800, 280),
    ],
  },
  {
    id: "twoColumns",
    name: "Two columns",
    build: () => [
      textObject("Title", 80, 50, 800, 70, 30, "left"),
      bulletObject("Left column", 80, 160, 380, 300),
      bulletObject("Right column", 500, 160, 380, 300),
    ],
  },
  {
    id: "imageText",
    name: "Image + text",
    build: () => [
      textObject("Title", 80, 50, 800, 70, 30, "left"),
      { ...textObject("Add an image", 80, 160, 400, 300, 16, "center") },
      bulletObject("Describe the image", 510, 170, 370, 280),
    ],
  },
  {
    id: "section",
    name: "Section header",
    build: () => [textObject("Section title", 80, 220, 800, 100, 36, "center")],
  },
  { id: "blank", name: "Blank", build: () => [] },
  {
    id: "quote",
    name: "Quote",
    build: () => [textObject("“An important quote goes here.”", 140, 180, 680, 180, 28, "center")],
  },
  {
    id: "comparison",
    name: "Comparison",
    build: () => [
      textObject("Option A", 80, 80, 380, 60, 24, "left"),
      textObject("Option B", 500, 80, 380, 60, 24, "left"),
      bulletObject("Details", 80, 170, 380, 280),
      bulletObject("Details", 500, 170, 380, 280),
    ],
  },
];

/**
 * Title + bullet slides for a validated AI outline, built with the same
 * "Title + content" layout as New slide. A model reply never becomes markup:
 * titles and bullets are plain paragraph text.
 */
export function outlineSlides(
  deck: Deck,
  outline: AiOutlineSlide[],
  inherit: { masterId?: string | null; layoutId?: string | null } = {},
): Slide[] {
  const layout = LAYOUTS.find((candidate) => candidate.id === "titleContent")!;
  return outline.map((entry) => {
    const objects = layout.build(deck).map((object, index) => ({ ...object, z: index + 1 }));
    const [title, body] = objects;
    title.text!.paragraphs[0].text = entry.title;
    const bullet = body.text!.paragraphs[0];
    body.text!.paragraphs = (entry.bullets.length > 0 ? entry.bullets : [""]).map((text) => ({ ...bullet, text }));
    return {
      id: uid(),
      layout: "titleContent",
      masterId: inherit.masterId ?? null,
      layoutId: inherit.layoutId ?? null,
      background: null,
      transition: null,
      transitionMs: 500,
      objects,
      animations: [],
      notes: "",
    };
  });
}
