/** Floating deck-wide Find & Replace bar for Impress (slides, nested groups, tables and notes). */
import { useEffect, useMemo, useRef, useState } from "react";
import { CaseSensitive, ChevronDown, ChevronRight, ChevronUp, Replace, X } from "lucide-react";
import { useT } from "../../lib/i18n";
import type { Deck } from "../../lib/office-types";
import { findDeckMatches, replaceAllDeckMatches, replaceDeckMatch, type ImpressMatch } from "./find-replace";

export function ImpressFindBar({
  deck,
  initialReplace = false,
  onNavigate,
  onReplaceDeck,
  onClose,
}: {
  deck: Deck;
  initialReplace?: boolean;
  onNavigate: (match: ImpressMatch) => void;
  onReplaceDeck: (nextDeck: Deck) => void;
  onClose: () => void;
}) {
  const t = useT();
  const findInputRef = useRef<HTMLInputElement | null>(null);
  const [query, setQuery] = useState("");
  const [replacement, setReplacement] = useState("");
  const [showReplace, setShowReplace] = useState(initialReplace);
  const [lastInitialReplace, setLastInitialReplace] = useState(initialReplace);
  const [matchCase, setMatchCase] = useState(false);
  const [includeNotes, setIncludeNotes] = useState(true);
  const [cursor, setCursor] = useState(0);
  const [status, setStatus] = useState<string | null>(null);

  if (initialReplace !== lastInitialReplace) {
    setLastInitialReplace(initialReplace);
    if (initialReplace) setShowReplace(true);
  }

  useEffect(() => {
    findInputRef.current?.focus();
    findInputRef.current?.select();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const matches = useMemo(
    () => findDeckMatches(deck, query, { matchCase, includeNotes }),
    [deck, query, matchCase, includeNotes],
  );
  const activeIndex = matches.length > 0 ? ((cursor % matches.length) + matches.length) % matches.length : -1;

  const updateQuery = (nextQuery: string) => {
    setQuery(nextQuery);
    setStatus(null);
    setCursor(0);
    const nextMatches = findDeckMatches(deck, nextQuery, { matchCase, includeNotes });
    if (nextMatches.length > 0) onNavigate(nextMatches[0]);
  };

  const step = (delta: number) => {
    if (matches.length === 0) return;
    const nextIdx = (activeIndex + delta + matches.length) % matches.length;
    setCursor(nextIdx);
    onNavigate(matches[nextIdx]);
  };

  const handleReplaceOne = () => {
    if (activeIndex < 0) return;
    const current = matches[activeIndex];
    const nextDeck = replaceDeckMatch(deck, current, replacement);
    onReplaceDeck(nextDeck);
    setStatus(null);
    const remaining = findDeckMatches(nextDeck, query, { matchCase, includeNotes });
    if (remaining.length > 0) {
      const nextIdx = Math.min(activeIndex, remaining.length - 1);
      setCursor(nextIdx);
      onNavigate(remaining[nextIdx]);
    } else {
      setCursor(0);
    }
  };

  const handleReplaceAll = () => {
    const { deck: nextDeck, count } = replaceAllDeckMatches(deck, query, replacement, { matchCase, includeNotes });
    if (count > 0) onReplaceDeck(nextDeck);
    setStatus(t("impress.replacedCount", { count }));
    setCursor(0);
  };

  const toggleMatchCase = () => {
    const next = !matchCase;
    setMatchCase(next);
    setCursor(0);
    const nextMatches = findDeckMatches(deck, query, { matchCase: next, includeNotes });
    if (nextMatches.length > 0) onNavigate(nextMatches[0]);
  };

  const toggleIncludeNotes = () => {
    const next = !includeNotes;
    setIncludeNotes(next);
    setCursor(0);
    const nextMatches = findDeckMatches(deck, query, { matchCase, includeNotes: next });
    if (nextMatches.length > 0) onNavigate(nextMatches[0]);
  };

  return (
    <div className="impress-find-bar" role="region" aria-label={t("impress.findReplace")}>
      <div className="impress-find-row">
        <button
          type="button"
          className="icon-btn"
          aria-label={t("impress.findReplace")}
          aria-expanded={showReplace}
          onClick={() => setShowReplace((open) => !open)}
        >
          {showReplace ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        </button>
        <input
          ref={findInputRef}
          type="search"
          className="impress-find-input"
          value={query}
          placeholder={t("impress.findPlaceholder")}
          aria-label={t("impress.findPlaceholder")}
          onChange={(event) => updateQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              step(event.shiftKey ? -1 : 1);
            }
          }}
        />
        <span className="impress-find-count">
          {status ??
            (query ? (matches.length > 0 ? `${activeIndex + 1} / ${matches.length}` : t("impress.noMatches")) : "")}
        </span>
        <button
          type="button"
          className={`impress-find-toggle${matchCase ? " is-active" : ""}`}
          aria-pressed={matchCase}
          aria-label={t("impress.matchCase")}
          title={t("impress.matchCase")}
          onClick={toggleMatchCase}
        >
          <CaseSensitive size={14} />
        </button>
        <button
          type="button"
          className={`impress-find-toggle${includeNotes ? " is-active" : ""}`}
          aria-pressed={includeNotes}
          title={t("impress.includeNotes")}
          onClick={toggleIncludeNotes}
        >
          {t("impress.includeNotes")}
        </button>
        <button
          type="button"
          className="icon-btn"
          disabled={matches.length === 0}
          aria-label={t("impress.findPrev")}
          title={t("impress.findPrev")}
          onClick={() => step(-1)}
        >
          <ChevronUp size={14} />
        </button>
        <button
          type="button"
          className="icon-btn"
          disabled={matches.length === 0}
          aria-label={t("impress.findNext")}
          title={t("impress.findNext")}
          onClick={() => step(1)}
        >
          <ChevronDown size={14} />
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label={t("common.close")}
          title={t("common.close")}
          onClick={onClose}
        >
          <X size={14} />
        </button>
      </div>
      {showReplace ? (
        <div className="impress-find-row">
          <span className="impress-find-spacer" aria-hidden="true">
            <Replace size={13} />
          </span>
          <input
            type="text"
            className="impress-find-input"
            value={replacement}
            placeholder={t("impress.replacePlaceholder")}
            aria-label={t("impress.replacePlaceholder")}
            onChange={(event) => setReplacement(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                handleReplaceOne();
              }
            }}
          />
          <button type="button" className="btn btn-sm" disabled={activeIndex < 0} onClick={handleReplaceOne}>
            {t("impress.replaceOne")}
          </button>
          <button type="button" className="btn btn-sm" disabled={matches.length === 0} onClick={handleReplaceAll}>
            {t("impress.replaceAll")}
          </button>
        </div>
      ) : null}
    </div>
  );
}
