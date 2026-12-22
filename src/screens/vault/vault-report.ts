/**
 * Pure helpers for Vault RAG 2.0: extracting a highlightable search phrase from
 * a citation snippet and formatting multi-turn Q&A transcripts for Writer export.
 */

export interface VaultCitationItem {
  documentId: string;
  path: string;
  fileName: string;
  page: number | null;
  matchLabel: string;
  snippet: string;
  score: number | null;
}

export interface VaultConversationTurn {
  question: string;
  answer: string;
  citations: VaultCitationItem[];
  model?: string;
  mode?: string;
}

/** Extracts a concise 3-5 word phrase from a snippet for Reader `<mark>` highlighting. */
export function pickCitationQuery(snippet: string): string {
  const cleaned = snippet
    .replace(/<\/?vault_excerpt[^>]*>/gi, " ")
    .replace(/[…"'`“”‘’()[\]{}<>|\\/*_#]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (!cleaned) return "";
  const words = cleaned
    .split(" ")
    .map((w) => w.replace(/^[,.:;!?-]+|[,.:;!?-]+$/g, ""))
    .filter((w) => w.length > 0);
  if (words.length === 0) return "";
  const slice = words.slice(0, 5);
  return slice.join(" ").slice(0, 80).trim();
}

/** Formats a multi-turn Vault RAG conversation into Markdown ready for Writer export. */
export function formatVaultConversationMarkdown(turns: VaultConversationTurn[], collectionName?: string): string {
  const lines: string[] = [];
  lines.push(collectionName ? `# Vault Research Report — ${collectionName}` : "# Vault Research Report");
  lines.push("");

  turns.forEach((turn, idx) => {
    lines.push(`## ${idx + 1}. ${turn.question.trim()}`);
    lines.push("");
    if (turn.answer.trim()) {
      lines.push(turn.answer.trim());
      lines.push("");
    }
    if (turn.citations.length > 0) {
      lines.push("### Sources");
      turn.citations.forEach((cit, cIdx) => {
        const loc = cit.page ? `p. ${cit.page}` : cit.matchLabel || "document";
        const snippet = cit.snippet.replace(/\s+/g, " ").trim();
        lines.push(`- [${cIdx + 1}] **${cit.fileName}** (${loc})${snippet ? `: "${snippet}"` : ""}`);
      });
      lines.push("");
    }
  });

  return lines.join("\n").trim() + "\n";
}
