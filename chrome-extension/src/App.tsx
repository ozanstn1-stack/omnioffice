import { useEffect, useMemo, useState } from "react";
import {
  AlignJustify,
  BookCopy,
  Bookmark,
  BookOpen,
  Combine,
  Crop,
  Download,
  FileCheck2,
  Files,
  FolderClock,
  GitCompare,
  Hash,
  Home,
  Images,
  Layers,
  Minimize2,
  Moon,
  Puzzle,
  Scissors,
  ShieldCheck,
  Stamp,
  Sun,
  Wand2,
} from "lucide-react";
import { Badge, Button, IconButton, Modal, Spinner } from "./components/ui";
import { trExt, useExtLang } from "./lib/i18n";
import { ScreenId } from "./lib/nav";
import { HomeScreen } from "./screens/Home";
import { ReaderScreen } from "./screens/Reader";
import { MergeScreen } from "./screens/Merge";
import { OrganizeScreen } from "./screens/Organize";
import { SplitScreen } from "./screens/Split";
import { PageOpsScreen } from "./screens/PageOps";
import { CropResizeScreen } from "./screens/CropResize";
import { FormFillScreen } from "./screens/FormFill";
import { CompareScreen } from "./screens/Compare";
import { BookletNupScreen } from "./screens/BookletNup";
import { BookmarksScreen } from "./screens/Bookmarks";
import { CompressScreen } from "./screens/Compress";
import { WatermarkScreen } from "./screens/Watermark";
import { NumberingScreen } from "./screens/Numbering";
import { HeaderFooterScreen } from "./screens/HeaderFooter";
import { SanitizeScreen } from "./screens/Sanitize";
import { MetadataScreen } from "./screens/Metadata";
import { ConvertScreen } from "./screens/Convert";

import { setPendingFiles } from "./lib/pending";
import { openRemoteLink, parseRemoteLink, type RemoteLink } from "./lib/remotelink";
import { parseSelectedText, selectionError, selectionToPdf } from "./lib/selection";
import { loadStampFonts } from "./lib/session";

const THEME_KEY = "omnioffice-theme";
/** Key used before the rename; read once so the saved theme survives the update. */
const LEGACY_THEME_KEY = "pdfsak-theme";

function savedTheme(): string | null {
  try {
    return localStorage.getItem(THEME_KEY) ?? localStorage.getItem(LEGACY_THEME_KEY);
  } catch {
    return null;
  }
}

export default function App() {
  const [screen, setScreen] = useState<ScreenId>("home");
  // Bumped on every hand-off so the target screen remounts and picks the
  // pending file up even when it is already the open screen.
  const [openSeq, setOpenSeq] = useState(0);
  const [dark, setDark] = useState(() => savedTheme() !== "light");
  const [lang, toggleLang] = useExtLang();
  const [version, setVersion] = useState("");
  const [remoteLink, setRemoteLink] = useState<RemoteLink | null>(null);
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [remoteError, setRemoteError] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    try {
      localStorage.setItem(THEME_KEY, dark ? "dark" : "light");
    } catch {
      // Storage can be unavailable; the theme then just is not remembered.
    }
  }, [dark]);

  useEffect(() => {
    const manifest = typeof chrome !== "undefined" && chrome.runtime?.getManifest ? chrome.runtime.getManifest() : null;
    if (manifest?.version) setVersion(manifest.version);
  }, []);

  const navigate = (next: ScreenId, files?: File[]) => {
    if (files?.length) {
      setPendingFiles(files);
      setOpenSeq((value) => value + 1);
    }
    setScreen(next);
  };

  /** Opens a handed-over document in the reader (remounting it if open). */
  const openInReader = (file: File) => {
    setPendingFiles([file]);
    setOpenSeq((value) => value + 1);
    setScreen("reader");
  };

  // Context-menu deep links (`app.html#url=...` for a PDF link, `#text=...`
  // for selected text; written by background.js). The tab is often reused, so
  // the hash can change without a reload: listen for both the initial value
  // and later hashchange events.
  useEffect(() => {
    let cancelled = false;
    const read = () => {
      if (selectionError(location.hash)) {
        setRemoteLink(null);
        setRemoteError(
          "Chrome does not let extensions read this page (browser pages, the Web Store and the built-in PDF viewer). Select the text and try again.",
        );
        return;
      }
      const selection = parseSelectedText(location.hash);
      if (selection) {
        setRemoteLink(null);
        // The text is already here (no download), so it opens right away.
        void loadStampFonts()
          .then((fonts) => fonts.sans)
          .catch(() => undefined)
          .then((font) => selectionToPdf(selection, font))
          .then((file) => {
            if (!cancelled) openInReader(file);
          })
          .catch((error) => {
            if (!cancelled) setRemoteError(error instanceof Error ? error.message : String(error));
          });
        return;
      }
      const link = parseRemoteLink(location.hash);
      // A changed hash replaces the prompt: an invalid/removed link must never
      // leave a stale consent dialog for a different URL on screen.
      setRemoteLink(link);
      if (link) setRemoteError(null);
    };
    read();
    window.addEventListener("hashchange", read);
    return () => {
      cancelled = true;
      window.removeEventListener("hashchange", read);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const requestOriginPermission = (origin: string): Promise<boolean> => {
    const permissions = typeof chrome !== "undefined" ? chrome.permissions : undefined;
    if (!permissions?.request) return Promise.resolve(true);
    return new Promise((resolve) => {
      try {
        permissions.request({ origins: [origin] }, (granted) => resolve(Boolean(granted)));
      } catch {
        resolve(false);
      }
    });
  };

  const openRemote = async () => {
    if (!remoteLink) return;
    setRemoteBusy(true);
    setRemoteError(null);
    try {
      const file = await openRemoteLink(remoteLink, { requestPermission: requestOriginPermission });
      setRemoteLink(null);
      openInReader(file);
    } catch (error) {
      setRemoteError(error instanceof Error ? error.message : String(error));
    } finally {
      setRemoteBusy(false);
    }
  };

  // Development hook (used by the automated browser validation):
  //   app.html?demo=1&screen=reader   generates a sample PDF and opens it.
  useEffect(() => {
    const params = new URLSearchParams(location.search);
    if (!params.has("demo")) return;
    const target = (params.get("screen") as ScreenId | null) ?? "reader";
    void import("./lib/demo").then(async ({ makeDemoPdf }) => {
      const file = await makeDemoPdf(5, params.get("label") ?? "Demo document");
      setPendingFiles([file]);
      setScreen(target);
    });
  }, []);

  const screens: Record<ScreenId, React.ReactElement> = useMemo(
    () => ({
      home: <HomeScreen onNavigate={navigate} />,
      reader: <ReaderScreen />,
      merge: <MergeScreen />,
      organize: <OrganizeScreen />,
      split: <SplitScreen />,
      compress: <CompressScreen />,
      convert: <ConvertScreen />,
      pageops: <PageOpsScreen />,
      crop: <CropResizeScreen />,
      formfill: <FormFillScreen />,
      compare: <CompareScreen />,
      booklet: <BookletNupScreen />,
      bookmarks: <BookmarksScreen />,
      watermark: <WatermarkScreen />,
      numbering: <NumberingScreen />,
      headerfooter: <HeaderFooterScreen />,
      sanitize: <SanitizeScreen />,
      metadata: <MetadataScreen />,
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  const groups: { label?: string; items: { id: ScreenId; label: string; icon: React.ReactElement }[] }[] = [
    {
      items: [
        { id: "home", label: trExt(lang, "home"), icon: <Home size={16} /> },
        { id: "reader", label: trExt(lang, "reader"), icon: <BookOpen size={16} /> },
      ],
    },
    {
      label: trExt(lang, "tools"),
      items: [
        { id: "merge", label: "Merge", icon: <Combine size={16} /> },
        { id: "organize", label: "Organize Pages", icon: <Layers size={16} /> },
        { id: "split", label: "Split", icon: <Scissors size={16} /> },
        { id: "pageops", label: "Page Tools", icon: <Wand2 size={16} /> },
        { id: "crop", label: trExt(lang, "crop"), icon: <Crop size={16} /> },
        { id: "formfill", label: trExt(lang, "formfill"), icon: <FileCheck2 size={16} /> },
        { id: "compare", label: trExt(lang, "compare"), icon: <GitCompare size={16} /> },
        { id: "booklet", label: "Booklet & N-up", icon: <BookCopy size={16} /> },
        { id: "bookmarks", label: "Bookmarks", icon: <Bookmark size={16} /> },
        { id: "compress", label: "Compress", icon: <Minimize2 size={16} /> },
        { id: "watermark", label: "Watermark", icon: <Stamp size={16} /> },
        { id: "numbering", label: "Page Numbers", icon: <Hash size={16} /> },
        { id: "headerfooter", label: "Headers & Bates", icon: <AlignJustify size={16} /> },
        { id: "sanitize", label: "Sanitize", icon: <ShieldCheck size={16} /> },
        { id: "metadata", label: "Metadata", icon: <Files size={16} /> },
      ],
    },
    {
      label: "Convert",
      items: [{ id: "convert", label: "PDF ↔ Images", icon: <Images size={16} /> }],
    },
  ];

  return (
    <div className="flex h-full" style={{ background: "var(--bg)" }}>
      <aside className="flex flex-col shrink-0 border-r" style={{ width: 224, borderColor: "var(--border)", background: "var(--bg-soft)" }}>
        <div className="flex items-center gap-2.5 px-3.5 py-4">
          <div className="w-9 h-9 rounded-xl flex items-center justify-center shrink-0" style={{ background: "var(--accent)", color: "var(--accent-text)" }}>
            <Puzzle size={18} />
          </div>
          <div className="min-w-0">
            <p className="font-bold text-[13.5px] leading-tight truncate">OmniOffice</p>
            <p className="text-[11px] muted truncate">{version ? `v${version} · ` : ""}browser</p>
          </div>
        </div>

        <nav className="flex-1 overflow-y-auto px-2 pb-3">
          {groups.map((group, index) => (
            <div key={index}>
              {group.label ? <p className="nav-group-label">{group.label}</p> : null}
              {group.items.map((item) => (
                <button key={item.id} className="nav-item" data-active={screen === item.id} onClick={() => navigate(item.id)}>
                  <span className="shrink-0">{item.icon}</span>
                  <span className="truncate">{item.label}</span>
                </button>
              ))}
            </div>
          ))}
        </nav>

        <div className="px-3 py-3 border-t flex items-center justify-between" style={{ borderColor: "var(--border)" }}>
          <Badge tone="ok">{trExt(lang, "offline")}</Badge>
          <div className="flex items-center gap-1">
            <button
              type="button"
              className="btn btn-sm px-1.5 text-[11px]"
              aria-label={trExt(lang, "toggleLang")}
              onClick={toggleLang}
            >
              {lang === "tr" ? "TR" : "EN"}
            </button>
            <IconButton label={trExt(lang, "toggleTheme")} onClick={() => setDark((previous) => !previous)}>
              {dark ? <Sun size={15} /> : <Moon size={15} />}
            </IconButton>
            <IconButton label={trExt(lang, "extensions")} onClick={() => window.open("chrome://extensions", "_blank")}>
              <FolderClock size={15} />
            </IconButton>
          </div>
        </div>
      </aside>

      <main className="flex-1 min-w-0 h-full relative">
        <div key={`${screen}:${openSeq}`} className="h-full">
          {screens[screen]}
        </div>
      </main>

      {remoteLink ? (
        <Modal
          title="Open linked PDF?"
          onClose={() => setRemoteLink(null)}
          footer={
            <>
              <Button onClick={() => setRemoteLink(null)}>Cancel</Button>
              <Button
                variant="primary"
                onClick={() => void openRemote()}
                disabled={remoteBusy}
                icon={remoteBusy ? <Spinner size={14} /> : <Download size={14} />}
                data-testid="remote-link-open"
              >
                Download and open
              </Button>
            </>
          }
        >
          <div data-testid="remote-link-banner">
            <p className="text-[13px]">
              The browser passed a document from the context menu. It is downloaded once, opened locally and never uploaded anywhere.
            </p>
            <p className="text-xs muted mt-2 break-all" data-testid="remote-link-host">
              {remoteLink.host}
            </p>
            <p className="text-xs muted break-all">{remoteLink.url}</p>
            {remoteError ? (
              <p className="text-xs mt-2" style={{ color: "var(--danger, #b91c1c)" }} data-testid="remote-link-error">
                {remoteError}
              </p>
            ) : null}
          </div>
        </Modal>
      ) : null}

      {remoteError && !remoteLink ? (
        <div
          role="alert"
          data-testid="selection-error"
          className="fixed bottom-4 right-4 max-w-sm rounded-lg border px-3 py-2 text-xs flex items-start gap-2"
          style={{ background: "var(--bg)", borderColor: "var(--border)", color: "var(--danger, #b91c1c)" }}
        >
          <span className="flex-1">Could not open the text as a PDF: {remoteError}</span>
          <button type="button" className="muted" aria-label="Dismiss" onClick={() => setRemoteError(null)}>
            ×
          </button>
        </div>
      ) : null}
    </div>
  );
}
