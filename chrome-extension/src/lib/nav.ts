export type ScreenId =
  | "home"
  | "reader"
  | "merge"
  | "organize"
  | "split"
  | "compress"
  | "convert"
  | "pageops"
  | "booklet"
  | "bookmarks"
  | "watermark"
  | "numbering"
  | "headerfooter"
  | "sanitize"
  | "metadata"
  | "crop"
  | "formfill"
  | "compare";

export interface NavEntry {
  id: ScreenId;
  label: string;
  icon: string;
  group: string;
}

export const NAV: NavEntry[] = [
  { id: "home", label: "Home", icon: "home", group: "" },
  { id: "reader", label: "Read", icon: "book", group: "" },
  { id: "merge", label: "Merge", icon: "combine", group: "PDF tools" },
  { id: "organize", label: "Organize Pages", icon: "layers", group: "PDF tools" },
  { id: "split", label: "Split", icon: "scissors", group: "PDF tools" },
  { id: "pageops", label: "Page Tools", icon: "wand", group: "PDF tools" },
  { id: "crop", label: "Crop & Resize", icon: "crop", group: "PDF tools" },
  { id: "formfill", label: "Form Fill", icon: "form", group: "PDF tools" },
  { id: "compare", label: "Compare PDFs", icon: "compare", group: "PDF tools" },
  { id: "booklet", label: "Booklet & N-up", icon: "book", group: "PDF tools" },
  { id: "bookmarks", label: "Bookmarks", icon: "bookmark", group: "PDF tools" },
  { id: "compress", label: "Compress", icon: "minimize", group: "PDF tools" },
  { id: "watermark", label: "Watermark", icon: "stamp", group: "PDF tools" },
  { id: "numbering", label: "Page Numbers", icon: "hash", group: "PDF tools" },
  { id: "headerfooter", label: "Headers & Bates", icon: "align", group: "PDF tools" },
  { id: "sanitize", label: "Sanitize", icon: "shield", group: "PDF tools" },
  { id: "metadata", label: "Metadata", icon: "files", group: "PDF tools" },
  { id: "convert", label: "Convert", icon: "images", group: "Convert" },
];
