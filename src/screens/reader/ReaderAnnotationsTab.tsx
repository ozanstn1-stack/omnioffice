import { useEffect, useMemo, useState } from "react";
import { Copy, FileText, Search } from "lucide-react";
import { Badge, Button, Spinner, TextInput } from "../../components/ui";
import { fileBaseName } from "../../lib/format";
import { useT } from "../../lib/i18n";
import type { Navigate } from "../../lib/nav";
import {
  filterAnnotations,
  formatAnnotationsMarkdown,
  type AnnotationFilterKind,
  type ReviewAnnotationItem,
} from "../../lib/reader-notes-export";
import { useToasts } from "../../lib/store";
import { call } from "../../lib/typed-call";
import { openExcerptInWriter } from "./reader-ai-export";

const KIND_FILTERS: AnnotationFilterKind[] = ["all", "highlight", "underline", "strike", "note", "other"];

/** Lazy Annotations review tab inside ReaderSidePanel. */
export function ReaderAnnotationsTab({
  path,
  password,
  onJumpToPage,
  onNavigate,
}: {
  path: string;
  password?: string;
  onJumpToPage: (page: number) => void;
  onNavigate?: Navigate;
}) {
  const t = useT();
  const [items, setItems] = useState<ReviewAnnotationItem[]>([]);
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [kind, setKind] = useState<AnnotationFilterKind>("all");
  const [query, setQuery] = useState("");
  const currentKey = `${path}::${password ?? ""}`;
  const loading = loadedKey !== currentKey;

  useEffect(() => {
    let cancelled = false;
    call((c) => c.pdfListAnnotations(path, password ?? null))
      .then((res) => {
        if (!cancelled) {
          setItems(
            res.map((a) => ({
              page: a.page,
              subtype: a.kind,
              contents: a.text,
              hidden: false,
            })),
          );
          setError(null);
        }
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoadedKey(currentKey);
      });
    return () => {
      cancelled = true;
    };
  }, [path, password, currentKey]);

  const filtered = useMemo(() => filterAnnotations(items, kind, query), [items, kind, query]);
  const title = fileBaseName(path) || "PDF";

  const copyMarkdown = () => {
    const md = formatAnnotationsMarkdown(filtered, title);
    void navigator.clipboard?.writeText(md).catch(() => undefined);
    useToasts.getState().push({ kind: "info", title: t("reader.notesCopied") });
  };

  const openInWriter = () => {
    if (!onNavigate) return;
    const md = formatAnnotationsMarkdown(filtered, title);
    openExcerptInWriter(path, md, 1, onNavigate);
  };

  return (
    <div className="flex flex-col gap-2.5 flex-1 min-h-0" data-testid="reader-annotations-tab">
      <div className="flex items-center gap-1.5">
        <Search size={13} className="muted shrink-0" aria-hidden />
        <TextInput
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("reader.notesSearch")}
          className="flex-1"
        />
      </div>

      <div className="flex flex-wrap gap-1">
        {KIND_FILTERS.map((k) => (
          <button
            key={k}
            type="button"
            className={`btn btn-xs${kind === k ? " btn-primary" : ""}`}
            onClick={() => setKind(k)}
          >
            {t(`reader.noteFilter.${k}`)}
          </button>
        ))}
      </div>

      {filtered.length > 0 ? (
        <div className="flex items-center gap-1.5">
          <Button size="sm" variant="ghost" icon={<Copy size={12} />} onClick={copyMarkdown}>
            {t("reader.exportMarkdown")}
          </Button>
          {onNavigate ? (
            <Button size="sm" variant="ghost" icon={<FileText size={12} />} onClick={openInWriter}>
              {t("reader.openInWriter")}
            </Button>
          ) : null}
        </div>
      ) : null}

      {loading ? (
        <div className="flex items-center gap-2 text-xs muted py-3">
          <Spinner size={14} /> {t("common.loading")}
        </div>
      ) : error ? (
        <p className="text-xs" style={{ color: "var(--danger)" }}>
          {error}
        </p>
      ) : filtered.length === 0 ? (
        <p className="text-xs muted py-2">{t("reader.notesEmpty")}</p>
      ) : (
        <div className="flex flex-col gap-1.5 overflow-y-auto flex-1">
          {filtered.map((item, idx) => (
            <button
              key={`${item.page}-${item.subtype}-${idx}`}
              type="button"
              className="text-left card-soft px-2.5 py-2 text-[12px] hover:border-[var(--accent)] flex flex-col gap-1"
              onClick={() => onJumpToPage(item.page)}
            >
              <div className="flex items-center gap-1.5">
                <Badge tone="accent">{item.page}</Badge>
                <span className="muted text-[11px] font-medium">{item.subtype}</span>
              </div>
              {item.contents ? <span className="line-clamp-3">{item.contents}</span> : null}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
