import { useState } from "react";
import { BookMarked, Download, Plus, Trash2 } from "lucide-react";
import { useT } from "../../../lib/i18n";
import type { CitationEntry, CitationStyle } from "../../../lib/office-types";
import { uid } from "../../../lib/office-types";
import { Dialog } from "../../office-ui";
import { exportBibtex, formatInTextCitation } from "../citations";

const KEY_EXAMPLE = "smith2025";
const YEAR_EXAMPLE = "2025";
const URL_EXAMPLE = "https://doi.org/...";
const CITATION_STYLES: Array<{ value: CitationStyle; label: string }> = [
  { value: "apa", label: "APA" },
  { value: "ieee", label: "IEEE" },
  { value: "mla", label: "MLA" },
];

export function WriterCitationDialog({
  citations,
  style,
  onChangeStyle,
  onChangeCitations,
  onInsertCitation,
  onUpdateBibliography,
  onClose,
}: {
  citations: CitationEntry[];
  style: CitationStyle;
  onChangeStyle: (style: CitationStyle) => void;
  onChangeCitations: (next: CitationEntry[]) => void;
  onInsertCitation: (entry: CitationEntry, formatted: string) => void;
  onUpdateBibliography: () => void;
  onClose: () => void;
}) {
  const t = useT();
  const [key, setKey] = useState("");
  const [kind, setKind] = useState("article");
  const [authors, setAuthors] = useState("");
  const [title, setTitle] = useState("");
  const [year, setYear] = useState("");
  const [venue, setVenue] = useState("");
  const [url, setUrl] = useState("");

  const addSource = () => {
    if (!title.trim() && !authors.trim()) return;
    const cleanKey =
      key.trim() ||
      `${(authors.trim().split(/[\s,;]+/)[0] ?? "ref").toLowerCase().replace(/[^a-z0-9]/g, "")}${year.trim() || citations.length + 1}`;
    const entry: CitationEntry = {
      id: uid(),
      key: cleanKey,
      kind,
      authors: authors.trim(),
      title: title.trim(),
      year: year.trim(),
      venue: venue.trim(),
      url: url.trim(),
    };
    onChangeCitations([...citations, entry]);
    setKey("");
    setAuthors("");
    setTitle("");
    setYear("");
    setVenue("");
    setUrl("");
  };

  const downloadBibtex = () => {
    const bib = exportBibtex(citations);
    const blob = new Blob([bib], { type: "application/x-bibtex;charset=utf-8" });
    const href = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = href;
    a.download = "references.bib";
    a.click();
    URL.revokeObjectURL(href);
  };

  return (
    <Dialog title={t("writer.citations")} onClose={onClose}>
      <div className="flex flex-col gap-3" data-testid="writer-citation-dialog">
        <div className="flex items-center gap-2 flex-wrap">
          <label className="text-xs font-medium" htmlFor="citation-style-select">
            {t("writer.citationStyle")}
          </label>
          <select
            id="citation-style-select"
            className="input"
            value={style}
            onChange={(e) => onChangeStyle(e.target.value as CitationStyle)}
            style={{ width: 120 }}
          >
            {CITATION_STYLES.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="btn btn-soft btn-sm"
            onClick={onUpdateBibliography}
            disabled={citations.length === 0}
          >
            <BookMarked size={14} /> {t("writer.citationBibliography")}
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={downloadBibtex}
            disabled={citations.length === 0}
          >
            <Download size={14} /> {t("writer.citationBibtex")}
          </button>
        </div>

        <div className="grid gap-2" style={{ gridTemplateColumns: "1fr 1fr" }}>
          <input
            className="input"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            placeholder={KEY_EXAMPLE}
            aria-label={t("writer.citationKey")}
          />
          <select
            className="input"
            value={kind}
            onChange={(e) => setKind(e.target.value)}
            aria-label={t("writer.citationType")}
          >
            <option value="article">{t("writer.citationKindArticle")}</option>
            <option value="book">{t("writer.citationKindBook")}</option>
            <option value="conference">{t("writer.citationKindConference")}</option>
          </select>
          <input
            className="input"
            value={authors}
            onChange={(e) => setAuthors(e.target.value)}
            placeholder={t("writer.citationAuthors")}
            aria-label={t("writer.citationAuthors")}
          />
          <input
            className="input"
            value={year}
            onChange={(e) => setYear(e.target.value)}
            placeholder={YEAR_EXAMPLE}
            aria-label={t("writer.citationYear")}
          />
          <input
            className="input"
            style={{ gridColumn: "1 / -1" }}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder={t("writer.citationTitle")}
            aria-label={t("writer.citationTitle")}
          />
          <input
            className="input"
            value={venue}
            onChange={(e) => setVenue(e.target.value)}
            placeholder={t("writer.citationVenue")}
            aria-label={t("writer.citationVenue")}
          />
          <input
            className="input"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder={URL_EXAMPLE}
            aria-label={t("writer.citationUrl")}
          />
        </div>
        <div className="flex justify-end">
          <button
            type="button"
            className="btn btn-primary btn-sm"
            onClick={addSource}
            disabled={!title.trim() && !authors.trim()}
          >
            <Plus size={14} /> {t("writer.citationAdd")}
          </button>
        </div>

        <div className="flex flex-col gap-2" style={{ maxHeight: 220, overflowY: "auto" }}>
          {citations.length === 0 ? (
            <p className="text-xs muted">{t("writer.citationEmpty")}</p>
          ) : (
            citations.map((entry, idx) => {
              const marker = formatInTextCitation(entry, idx + 1, style);
              return (
                <div
                  key={entry.id}
                  className="flex items-center gap-2 p-2 rounded"
                  style={{ border: "1px solid var(--border)" }}
                >
                  <div className="flex-1 min-w-0">
                    <div className="text-xs font-semibold truncate">
                      {marker} · {entry.title || entry.key}
                    </div>
                    <div className="text-xs muted truncate">
                      {entry.authors}
                      {entry.venue ? ` · ${entry.venue}` : ""}
                    </div>
                  </div>
                  <button type="button" className="btn btn-soft btn-sm" onClick={() => onInsertCitation(entry, marker)}>
                    {t("writer.citationInsert")}
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={t("common.delete")}
                    onClick={() => onChangeCitations(citations.filter((item) => item.id !== entry.id))}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>
    </Dialog>
  );
}
