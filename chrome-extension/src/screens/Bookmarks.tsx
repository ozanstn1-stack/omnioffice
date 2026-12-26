import { useEffect, useState } from "react";
import { Bookmark, Plus, Trash2 } from "lucide-react";
import { Button, Card } from "../components/ui";
import { DropArea, ErrorBanner, FileChips, OptionCard, Results, RunBar, Screen, TwoColumn } from "../components/shell";
import { readBookmarks, writeBookmarks } from "../lib/pdf-v21";
import { resultFor, suggestedName, usePdfSession } from "../lib/session";
import type { BookmarkItem } from "../lib/types";

export function BookmarksScreen() {
  const session = usePdfSession({ accept: "pdf" });
  const [items, setItems] = useState<BookmarkItem[]>([]);
  const [loadedFor, setLoadedFor] = useState<string | null>(null);

  useEffect(() => {
    const file = session.primary;
    if (!file) {
      setItems([]);
      setLoadedFor(null);
      return;
    }
    const key = `${file.name}:${file.bytes.length}`;
    if (loadedFor === key) return;
    let active = true;
    void readBookmarks(file.bytes)
      .then((found) => {
        if (!active) return;
        setItems(found);
        setLoadedFor(key);
      })
      .catch(() => {
        if (!active) return;
        setItems([]);
        setLoadedFor(key);
      });
    return () => {
      active = false;
    };
  }, [loadedFor, session.primary]);

  const addItem = () => setItems((prev) => [...prev, { title: `Section ${prev.length + 1}`, page: 1 }]);
  const updateItem = (idx: number, patch: Partial<BookmarkItem>) =>
    setItems((prev) => prev.map((row, i) => (i === idx ? { ...row, ...patch } : row)));
  const removeItem = (idx: number) => setItems((prev) => prev.filter((_, i) => i !== idx));

  const run = () =>
    session.run(async () => {
      if (!session.primary) return;
      const out = await writeBookmarks(session.primary.bytes, items);
      const count = items.filter((i) => i.title.trim()).length;
      return resultFor(
        suggestedName(session.primary.name, "_bookmarked"),
        out,
        count === 0 ? "Bookmarks cleared" : `${count} bookmark${count === 1 ? "" : "s"} saved`,
      );
    }, "Saving bookmarks");

  return (
    <Screen
      title="PDF Bookmarks"
      subtitle="Read, edit, add, or clear PDF outline bookmarks locally with full Unicode support."
      actions={<Bookmark size={18} className="muted" />}
    >
      <TwoColumn
        main={
          !session.primary ? (
            <DropArea session={session} />
          ) : (
            <>
              <OptionCard title="Document">
                <FileChips session={session} />
              </OptionCard>
              <OptionCard title="Bookmarks">
                <div className="flex flex-col gap-2">
                  {items.length === 0 ? (
                    <p className="text-xs muted">No bookmarks yet. Add one below or save to clear existing outlines.</p>
                  ) : null}
                  {items.map((item, idx) => (
                    <div key={idx} className="flex items-center gap-2">
                      <input
                        type="text"
                        className="input flex-1 text-xs"
                        placeholder="Bookmark title"
                        value={item.title}
                        onChange={(e) => updateItem(idx, { title: e.target.value })}
                      />
                      <input
                        type="number"
                        className="input w-20 text-xs"
                        min={1}
                        aria-label="Target page"
                        value={item.page}
                        onChange={(e) => updateItem(idx, { page: Math.max(1, Number(e.target.value) || 1) })}
                      />
                      <button
                        type="button"
                        className="btn btn-sm"
                        aria-label="Remove bookmark"
                        onClick={() => removeItem(idx)}
                      >
                        <Trash2 size={14} />
                      </button>
                    </div>
                  ))}
                  <div>
                    <Button onClick={addItem} icon={<Plus size={14} />}>
                      Add bookmark
                    </Button>
                  </div>
                </div>
              </OptionCard>
            </>
          )
        }
        side={
          <>
            <Card soft className="p-4 text-xs muted leading-relaxed">
              Bookmark titles are encoded in UTF-16BE so Turkish characters (ğ, ü, ş, ı, İ, ö, ç) display cleanly in every PDF viewer.
            </Card>
            <ErrorBanner error={session.error} />
            <Results results={session.results} onClear={() => session.setResults([])} />
          </>
        }
      />
      <RunBar session={session} runLabel="Save bookmarks" onRun={() => void run()} disabled={!session.primary} />
    </Screen>
  );
}
