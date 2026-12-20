export interface ReviewAnnotationItem {
  page: number;
  subtype: string;
  contents: string;
  hidden: boolean;
}

export type AnnotationFilterKind = "all" | "highlight" | "underline" | "strike" | "note" | "other";

export function normalizeAnnotationKind(subtype: string): Exclude<AnnotationFilterKind, "all"> {
  const lower = subtype.toLowerCase();
  if (lower.includes("highlight")) return "highlight";
  if (lower.includes("underline")) return "underline";
  if (lower.includes("strike")) return "strike";
  if (lower === "text" || lower.includes("note") || lower.includes("freetext")) return "note";
  return "other";
}

export function filterAnnotations(
  items: readonly ReviewAnnotationItem[],
  kind: AnnotationFilterKind,
  query: string,
): ReviewAnnotationItem[] {
  const q = query.trim().toLowerCase();
  return items.filter((item) => {
    if (item.hidden) return false;
    if (kind !== "all" && normalizeAnnotationKind(item.subtype) !== kind) return false;
    if (!q) return true;
    return (
      item.contents.toLowerCase().includes(q) || item.subtype.toLowerCase().includes(q) || String(item.page).includes(q)
    );
  });
}

/** Formats visible PDF annotations grouped by page number as clean Markdown. */
export function formatAnnotationsMarkdown(items: readonly ReviewAnnotationItem[], title: string): string {
  const visible = items.filter((item) => !item.hidden);
  const byPage = new Map<number, ReviewAnnotationItem[]>();
  for (const item of visible) {
    const list = byPage.get(item.page) ?? [];
    list.push(item);
    byPage.set(item.page, list);
  }
  const pages = [...byPage.keys()].sort((a, b) => a - b);
  const lines: string[] = [`# ${title || "PDF Notes"}`, ""];
  if (pages.length === 0) {
    lines.push("_No annotations found._");
    return lines.join("\n");
  }
  for (const page of pages) {
    lines.push(`## Page ${page}`, "");
    for (const item of byPage.get(page) ?? []) {
      const text = item.contents.trim() || "(no text)";
      lines.push(`- **${item.subtype}**: ${text}`);
    }
    lines.push("");
  }
  return lines.join("\n").trimEnd();
}

/** Formats a PDF page label alongside its 1-based physical index when distinct. */
export function formatPageIndicator(page: number, pageCount: number, pageLabels?: readonly string[]): string {
  const label = pageLabels?.[page - 1]?.trim();
  if (label && label !== String(page)) {
    return `${label} (${page} / ${pageCount})`;
  }
  return `${page} / ${pageCount}`;
}
