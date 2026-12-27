/** Safe Markdown block & inline tokenizer for Notes 2.0 (never uses dangerouslySetInnerHTML). */

export type NoteInlineToken =
  | { kind: "text"; value: string }
  | { kind: "bold"; value: string }
  | { kind: "italic"; value: string }
  | { kind: "code"; value: string }
  | { kind: "wikilink"; target: string };

export type NoteBlock =
  | { kind: "heading"; level: 1 | 2 | 3; text: string; line: number }
  | { kind: "checkbox"; checked: boolean; text: string; line: number }
  | { kind: "bullet"; text: string; line: number }
  | { kind: "quote"; text: string; line: number }
  | { kind: "paragraph"; text: string; line: number };

export function parseNoteBlocks(markdown: string): NoteBlock[] {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const blocks: NoteBlock[] = [];
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i]!;
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const heading = trimmed.match(/^(#{1,3})\s+(.*)$/);
    if (heading) {
      blocks.push({ kind: "heading", level: heading[1]!.length as 1 | 2 | 3, text: heading[2]!, line: i });
      continue;
    }
    const checkbox = trimmed.match(/^[-*]\s+\[([ xX])\]\s+(.*)$/);
    if (checkbox) {
      blocks.push({ kind: "checkbox", checked: checkbox[1]!.toLowerCase() === "x", text: checkbox[2]!, line: i });
      continue;
    }
    const bullet = trimmed.match(/^[-*]\s+(.*)$/);
    if (bullet) {
      blocks.push({ kind: "bullet", text: bullet[1]!, line: i });
      continue;
    }
    const quote = trimmed.match(/^>\s?(.*)$/);
    if (quote) {
      blocks.push({ kind: "quote", text: quote[1]!, line: i });
      continue;
    }
    blocks.push({ kind: "paragraph", text: trimmed, line: i });
  }
  return blocks;
}

export function tokenizeNoteInline(text: string): NoteInlineToken[] {
  const tokens: NoteInlineToken[] = [];
  const re = /(\[\[[^\]]+\]\]|`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g;
  let last = 0;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text)) !== null) {
    if (match.index > last) tokens.push({ kind: "text", value: text.slice(last, match.index) });
    const raw = match[0]!;
    if (raw.startsWith("[[")) tokens.push({ kind: "wikilink", target: raw.slice(2, -2).trim() });
    else if (raw.startsWith("`")) tokens.push({ kind: "code", value: raw.slice(1, -1) });
    else if (raw.startsWith("**")) tokens.push({ kind: "bold", value: raw.slice(2, -2) });
    else tokens.push({ kind: "italic", value: raw.slice(1, -1) });
    last = match.index + raw.length;
  }
  if (last < text.length) tokens.push({ kind: "text", value: text.slice(last) });
  return tokens;
}

export function toggleMarkdownCheckbox(markdown: string, lineIndex: number): string {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const target = lines[lineIndex];
  if (!target) return markdown;
  if (/^\s*[-*]\s+\[\s\]\s+/.test(target)) {
    lines[lineIndex] = target.replace(/\[\s\]/, "[x]");
  } else if (/^\s*[-*]\s+\[[xX]\]\s+/.test(target)) {
    lines[lineIndex] = target.replace(/\[[xX]\]/, "[ ]");
  }
  return lines.join("\n");
}

export function extractWikiLinks(markdown: string): string[] {
  const links = new Set<string>();
  const re = /\[\[([^\]]+)\]\]/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(markdown)) !== null) {
    const target = match[1]!.trim();
    if (target) links.add(target);
  }
  return [...links];
}

export function findBacklinks(notes: Array<{ id: string; title: string; body: string }>, title: string) {
  const wanted = title.trim().toLocaleLowerCase("tr-TR");
  if (!wanted) return [];
  return notes.filter((note) => extractWikiLinks(note.body).some((link) => link.toLocaleLowerCase("tr-TR") === wanted));
}
