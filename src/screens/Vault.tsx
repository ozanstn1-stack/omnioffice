import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type * as specta from "../lib/generated/specta";
import { commands, unwrap } from "../lib/typed-ipc";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ExternalLink,
  FileText,
  FolderOpen,
  FolderPlus,
  HardDrive,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import {
  Badge,
  Button,
  Card,
  Checkbox,
  EmptyState,
  Field,
  IconButton,
  Modal,
  NumberInput,
  Spinner,
  TextInput,
  Toggle,
} from "../components/ui";
import { OptionCard, Screen, TwoColumn } from "../components/layout";
import { TabletMasterDetail } from "../components/tablet-master-detail";
import { useT } from "../lib/i18n";
import { HitRow } from "./vault-hits";
import { useScreenReady } from "../lib/screen-ready";
import { useDev } from "../lib/store";
import { devVaultFolders } from "./vault-dev";
import { errorMessage, useToasts } from "../lib/store";
import { cancelJob, onProgress, toAppError, vaultScan } from "../lib/api";
import { formatBytes, formatDate } from "../lib/format";
import { isAndroid, openAnyFile, pickOfficeFiles } from "../lib/mobile";
import type { Navigate } from "../lib/nav";
import type { ProgressPayload } from "../lib/types";

// The vault's wire types come from the Rust structs (tauri-specta, #316):
// results are the `_Serialize` shapes, requests the `_Deserialize` ones.
export type VaultConfig = specta.VaultConfig_Serialize;
export type VaultStatus = specta.VaultStatus_Serialize;
export type VaultImportFile = specta.VaultImportFile_Serialize;
export type VaultImportSkip = specta.VaultImportSkip_Serialize;
export type VaultImportReport = specta.VaultImportReport_Serialize;
export type VaultScanRequest = specta.VaultScanRequest_Deserialize;
export type VaultSearchRequest = specta.VaultSearchRequest_Deserialize;
export type VaultIndexReport = specta.VaultIndexReport;
export type VaultSearchHit = specta.VaultSearchHit;
export type VaultSearchResponse = specta.VaultSearchResponse_Serialize;

const VaultAskPanel = lazy(() => import("./vault/VaultAskPanel").then((m) => ({ default: m.VaultAskPanel })));

const DEFAULT_CONFIG: VaultConfig = {
  folders: [],
  includePdf: true,
  includeOffice: true,
  maxFileMb: 25,
  ocrScannedPdfs: false,
  collections: [],
  updatedAt: "",
};

function Row({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div
      className="flex items-baseline justify-between gap-3 py-1 border-b last:border-0"
      style={{ borderColor: "var(--border)" }}
    >
      <span className="text-xs muted">{label}</span>
      <span className="text-xs text-right break-words" style={{ color: "var(--text-1)" }}>
        {value}
      </span>
    </div>
  );
}

export function Vault({ initialFiles, onNavigate }: { initialFiles?: string[]; onNavigate?: Navigate } = {}) {
  const t = useT();
  // Android cannot browse folders: the user imports documents instead and the
  // backend indexes the app-private copies. `status` carries the platform
  // capabilities; the local probe is the fallback for an older backend.
  const android = isAndroid();
  const pushToast = useToasts((state) => state.push);
  const [config, setConfig] = useState<VaultConfig>(DEFAULT_CONFIG);
  const [status, setStatus] = useState<VaultStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [configError, setConfigError] = useState<string | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<ProgressPayload | null>(null);
  const [importing, setImporting] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [deleteImports, setDeleteImports] = useState(false);

  const [query, setQuery] = useState("");
  const [exact, setExact] = useState(false);
  const [phrase, setPhrase] = useState(false);
  const [fuzzy, setFuzzy] = useState(false);
  const [embeddingConsent, setEmbeddingConsent] = useState(false);
  const [buildingIndex, setBuildingIndex] = useState(false);
  const [extensions, setExtensions] = useState("");
  const [modifiedAfter, setModifiedAfter] = useState("");
  const [modifiedBefore, setModifiedBefore] = useState("");
  const [folderFilter, setFolderFilter] = useState("");
  const [limit, setLimit] = useState(50);
  const [offset, setOffset] = useState(0);
  const [searching, setSearching] = useState(false);
  const [result, setResult] = useState<VaultSearchResponse | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);

  const [hit, setHit] = useState<VaultSearchHit | null>(null);
  const [preview, setPreview] = useState("");
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const previewId = useRef("");

  // A development auto-run seeds the vault from the handed-over file's folder;
  // a normal launch never indexes anything on its own.
  const autoRun = useDev((state) => state.autoRun);
  const seedFolders = useMemo(() => devVaultFolders(initialFiles ?? []), [initialFiles]);
  const [seeding, setSeeding] = useState(seedFolders.length > 0 && autoRun && !android);
  const seeded = useRef(false);

  const busy = scanning || buildingIndex || Boolean(status?.scanning);
  const percent =
    progress && progress.total > 0 ? Math.min(100, Math.round((progress.current / progress.total) * 100)) : null;
  // The import flow is Android's replacement for folder selection; the
  // backend confirms both capabilities, the local probe keeps an older
  // backend usable.
  const canScanFolders = status?.canScanFolders ?? !android;
  const showImport = android && (status?.canImportFiles ?? true);

  const refreshStatus = useCallback(async () => {
    try {
      const next = await unwrap(commands.vaultStatus());
      setStatus(next);
      setStatusError(null);
    } catch (err) {
      setStatusError(errorMessage(err, t));
    }
  }, [t]);

  useEffect(() => {
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (!cancelled) void refreshStatus();
    });
    return () => {
      cancelled = true;
    };
  }, [refreshStatus]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void onProgress((payload) => {
      if (payload.jobId === "vault-scan" || payload.jobId === "vault-index") setProgress(payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  const saveConfig = useCallback(
    async (next: VaultConfig) => {
      setConfig(next);
      try {
        const saved = await unwrap(commands.vaultConfigure(next));
        setConfig(saved);
        setConfigError(null);
        await refreshStatus();
      } catch (err) {
        setConfigError(errorMessage(err, t));
      }
    },
    [refreshStatus, t],
  );

  const addFolder = async () => {
    // Android has no browsable folder picker; the button is hidden there, and
    // this guard keeps the handler honest if it is ever wired elsewhere.
    if (!canScanFolders) return;
    const picked = await openDialog({ directory: true, multiple: false, title: t("vault.addFolder") }).catch(
      () => null,
    );
    if (!picked) return;
    const path = String(Array.isArray(picked) ? picked[0] : picked);
    if (!path || config.folders.some((folder) => folder.toLowerCase() === path.toLowerCase())) return;
    await saveConfig({ ...config, folders: [...config.folders, path] });
  };

  const removeFolder = (folder: string) => {
    void saveConfig({ ...config, folders: config.folders.filter((entry) => entry !== folder) });
  };

  const startScan = async (folders: string[] = config.folders) => {
    setScanning(true);
    setScanError(null);
    setProgress(null);
    try {
      const request: VaultScanRequest = { folders, rescan: false, maxFiles: 20000 };
      const next = await vaultScan(request);
      setStatus(next);
      setStatusError(null);
    } catch (err) {
      if (toAppError(err).code !== "cancelled") {
        setScanError(errorMessage(err, t));
      }
      await refreshStatus();
    } finally {
      setScanning(false);
      setProgress(null);
    }
  };

  const startScanRef = useRef(startScan);
  // Kept current in an effect, not during render: a ref written while rendering
  // is exactly what the hook rules forbid.
  useEffect(() => {
    startScanRef.current = startScan;
  });

  useEffect(() => {
    if (seeded.current || !seedFolders.length || !autoRun || android) return;
    seeded.current = true;
    // The latest startScan, without making the effect depend on its identity.
    void (async () => {
      try {
        await startScanRef.current(seedFolders);
        setConfig((current) => ({
          ...current,
          folders: [...new Set([...current.folders, ...seedFolders])],
        }));
      } finally {
        setSeeding(false);
      }
    })();
  }, [autoRun, android, seedFolders]);

  useScreenReady("vault", status !== null && !busy && !seeding, String(status?.indexed ?? 0));

  const cancelScan = () => {
    void cancelJob("vault-scan").catch(() => undefined);
    void cancelJob("vault-index").catch(() => undefined);
  };

  const buildSemanticIndex = async () => {
    if (!embeddingConsent) return;
    setBuildingIndex(true);
    setScanError(null);
    setProgress(null);
    try {
      const report = await unwrap(commands.vaultIndexBuild(embeddingConsent));
      pushToast({
        kind: "success",
        title: t("vault.toast.indexUpdated", { embedded: report.embedded, reused: report.reused }),
      });
    } catch (err) {
      setScanError(errorMessage(err, t));
    } finally {
      setBuildingIndex(false);
      setProgress(null);
    }
  };

  /** Forgets the index/cache; optionally deletes the imported copies too. */
  const clearVault = async () => {
    setClearing(true);
    try {
      const next = await unwrap(commands.vaultClear(deleteImports));
      setStatus(next);
      setStatusError(null);
      setResult(null);
      setHit(null);
      setPreview("");
      setClearOpen(false);
      pushToast({ kind: "success", title: t("vault.clearDone") });
    } catch (err) {
      pushToast({ kind: "error", title: t("errors.title"), detail: errorMessage(err, t) });
    } finally {
      setClearing(false);
    }
  };

  /**
   * Android ingestion: the system picker returns documents (PDF and office
   * types), the backend copies them into the app-private vault and a rescan
   * indexes those copies. The picked cache paths are only an intermediate
   * hop - the vault copies are what persists and is searchable. Never scans
   * anything the user did not pick.
   */
  const importDocuments = async () => {
    setImporting(true);
    setScanError(null);
    try {
      const picked = await pickOfficeFiles(true);
      if (!picked.length) return;
      const report = await unwrap(commands.vaultImportFiles(picked));
      await startScan();
      if (report.imported.length) {
        pushToast({
          kind: "success",
          title: t("vault.importDone", { count: report.imported.length }),
          detail: report.skipped.length ? t("vault.importSkipped", { count: report.skipped.length }) : undefined,
        });
      } else {
        pushToast({
          kind: "info",
          title: t("vault.importNone"),
          detail: report.skipped.map((entry) => entry.reason).join("; ") || undefined,
        });
      }
    } catch (err) {
      setScanError(errorMessage(err, t));
    } finally {
      setImporting(false);
    }
  };

  const runSearch = async (nextOffset: number) => {
    const trimmed = query.trim();
    if (!trimmed) {
      setResult(null);
      setSearchError(null);
      return;
    }
    setOffset(nextOffset);
    setSearching(true);
    setSearchError(null);
    try {
      const request: VaultSearchRequest = {
        query: trimmed,
        exact,
        fuzzy,
        phrase,
        extensions: extensions
          .split(/[\s,;]+/)
          .map((value) => value.trim())
          .filter(Boolean),
        modifiedAfter: modifiedAfter || null,
        modifiedBefore: modifiedBefore || null,
        folder: folderFilter.trim() || null,
        limit,
        offset: nextOffset,
        embeddingConsent,
      };
      // Hybrid search: BM25 plus, when embeddings are configured and consented,
      // the stored chunk vectors fused with RRF. It falls back to keyword-only
      // when consent is off or the provider has no embeddings.
      const response = await unwrap(commands.vaultSearchHybrid(request));
      setResult(response);
    } catch (err) {
      setSearchError(errorMessage(err, t));
    } finally {
      setSearching(false);
    }
  };

  const selectHit = async (next: VaultSearchHit) => {
    previewId.current = next.documentId;
    setHit(next);
    setPreview("");
    setPreviewError(null);
    setPreviewLoading(true);
    try {
      const text = await unwrap(commands.vaultDocumentText(next.documentId));
      if (previewId.current === next.documentId) setPreview(text);
    } catch (err) {
      if (previewId.current === next.documentId) setPreviewError(errorMessage(err, t));
    } finally {
      if (previewId.current === next.documentId) setPreviewLoading(false);
    }
  };

  const openFile = async (path: string) => {
    try {
      await openAnyFile(path);
    } catch (err) {
      setPreviewError(errorMessage(err, t));
    }
  };

  return (
    <Screen
      title={t("vault.title")}
      subtitle={t("vault.subtitle")}
      actions={
        <Badge tone="ok">
          <span className="flex items-center gap-1">
            <ShieldCheck size={12} /> {t("nav.privacy")}
          </span>
        </Badge>
      }
    >
      <TwoColumn
        main={
          <>
            <Card soft className="p-4 flex items-start gap-3">
              <ShieldCheck size={16} className="shrink-0" style={{ color: "var(--ok)", marginTop: 2 }} />
              <div>
                <p className="font-semibold text-[13.5px]">{t("vault.privacyTitle")}</p>
                <p className="text-xs muted mt-1">{t("vault.privacyBody")}</p>
              </div>
            </Card>

            <OptionCard
              title={t("vault.foldersTitle")}
              action={
                canScanFolders ? (
                  <Button size="sm" variant="ghost" icon={<FolderPlus size={14} />} onClick={() => void addFolder()}>
                    {t("vault.addFolder")}
                  </Button>
                ) : null
              }
            >
              {android ? (
                <>
                  <p className="text-xs muted">{t("vault.androidImportNote")}</p>
                  {showImport ? (
                    <Button
                      variant="primary"
                      size="lg"
                      className="w-full"
                      icon={importing ? <Spinner size={15} /> : <Upload size={15} />}
                      onClick={() => void importDocuments()}
                      disabled={importing || busy}
                    >
                      {importing ? t("vault.importing") : t("vault.importDocuments")}
                    </Button>
                  ) : null}
                  {status ? (
                    <div className="card-soft flex items-center gap-2 px-3 py-2">
                      <HardDrive size={15} className="muted shrink-0" />
                      <span className="text-xs truncate flex-1">{t("vault.importedRootName")}</span>
                      <Badge>{t("vault.appPrivate")}</Badge>
                    </div>
                  ) : null}
                </>
              ) : null}

              {config.folders.length ? (
                <div className="flex flex-col gap-2">
                  {config.folders.map((folder) => (
                    <div
                      key={folder}
                      data-testid="vault-folder"
                      data-path={folder}
                      className="card-soft flex items-center gap-2 px-3 py-2"
                    >
                      <FolderOpen size={15} className="muted shrink-0" />
                      <span className="text-xs truncate flex-1" title={folder}>
                        {folder}
                      </span>
                      <IconButton label={t("vault.removeFolder")} onClick={() => removeFolder(folder)}>
                        <X size={14} />
                      </IconButton>
                    </div>
                  ))}
                </div>
              ) : !android ? (
                <EmptyState
                  icon={<FolderPlus size={22} />}
                  title={t("vault.noFolders")}
                  hint={t("vault.noFoldersHint")}
                  action={
                    <Button size="sm" icon={<FolderPlus size={14} />} onClick={() => void addFolder()}>
                      {t("vault.addFolder")}
                    </Button>
                  }
                />
              ) : null}

              {!android && status && status.folders > config.folders.length ? (
                <p className="text-xs" style={{ color: "var(--warn)" }}>
                  {t("vault.savedFoldersHint", { count: status.folders })}
                </p>
              ) : null}

              <div className="flex flex-col gap-1 border-t pt-3" style={{ borderColor: "var(--border)" }}>
                <Toggle
                  checked={config.includePdf}
                  onChange={(value) => void saveConfig({ ...config, includePdf: value })}
                  label={t("vault.includePdf")}
                />
                <Toggle
                  checked={config.includeOffice}
                  onChange={(value) => void saveConfig({ ...config, includeOffice: value })}
                  label={t("vault.includeOffice")}
                />
                <Toggle
                  checked={config.ocrScannedPdfs ?? false}
                  onChange={(value) => void saveConfig({ ...config, ocrScannedPdfs: value })}
                  label={t("vault.ocrScannedPdfs")}
                />
                <Field label={t("vault.maxFileMb")} className="max-w-[180px]">
                  <NumberInput
                    value={config.maxFileMb}
                    min={1}
                    max={2048}
                    onChange={(value) => void saveConfig({ ...config, maxFileMb: value })}
                    suffix="MB"
                  />
                </Field>
              </div>
              {configError ? (
                <p className="text-xs" style={{ color: "var(--danger)" }}>
                  {configError}
                </p>
              ) : null}
              {status ? (
                <div
                  className="flex items-start justify-between gap-3 border-t pt-3"
                  style={{ borderColor: "var(--border)" }}
                >
                  <div>
                    <p className="text-[13px] font-medium">{t("vault.clearTitle")}</p>
                    <p className="text-xs muted">{t("vault.clearHint")}</p>
                  </div>
                  <Button
                    variant="danger"
                    size="sm"
                    icon={<Trash2 size={14} />}
                    onClick={() => setClearOpen(true)}
                    disabled={busy || clearing}
                  >
                    {t("vault.clearAction")}
                  </Button>
                </div>
              ) : null}
            </OptionCard>

            <OptionCard title={t("vault.searchTitle")}>
              <form
                data-testid="vault-search"
                className="flex flex-col gap-3"
                onSubmit={(event) => {
                  event.preventDefault();
                  void runSearch(0);
                }}
              >
                <div className="flex items-end gap-2">
                  <Field label={t("vault.query")} className="flex-1">
                    <TextInput
                      value={query}
                      onChange={(event) => setQuery(event.target.value)}
                      placeholder={t("vault.queryPlaceholder")}
                      spellCheck={false}
                    />
                  </Field>
                  <Button
                    type="submit"
                    variant="primary"
                    icon={searching ? <Spinner size={14} /> : <Search size={15} />}
                    disabled={searching || !query.trim()}
                  >
                    {searching ? t("vault.searching") : t("vault.searchButton")}
                  </Button>
                </div>

                <div className="flex flex-wrap items-center gap-x-5 gap-y-1">
                  <Checkbox checked={exact} onChange={setExact} label={t("vault.exact")} />
                  <Checkbox checked={phrase} onChange={setPhrase} label={t("vault.phrase")} />
                  <Checkbox checked={fuzzy} onChange={setFuzzy} label={t("vault.fuzzy")} />
                </div>

                <div className="grid gap-3" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(190px, 1fr))" }}>
                  <Field label={t("vault.extensions")} hint={t("vault.extensionsHint")}>
                    <TextInput
                      value={extensions}
                      onChange={(event) => setExtensions(event.target.value)}
                      placeholder="pdf, docx, md"
                      spellCheck={false}
                    />
                  </Field>
                  <Field label={t("vault.modifiedAfter")}>
                    <TextInput
                      type="date"
                      value={modifiedAfter}
                      onChange={(event) => setModifiedAfter(event.target.value)}
                    />
                  </Field>
                  <Field label={t("vault.modifiedBefore")}>
                    <TextInput
                      type="date"
                      value={modifiedBefore}
                      onChange={(event) => setModifiedBefore(event.target.value)}
                    />
                  </Field>
                  <Field label={t("vault.folderFilter")}>
                    <TextInput
                      value={folderFilter}
                      onChange={(event) => setFolderFilter(event.target.value)}
                      placeholder={android ? t("vault.folderFilterAndroid") : "C:\\Documents"}
                      spellCheck={false}
                    />
                  </Field>
                  <Field label={t("vault.limit")}>
                    <NumberInput value={limit} min={1} max={200} onChange={setLimit} />
                  </Field>
                </div>
              </form>
            </OptionCard>

            <Suspense fallback={null}>
              <VaultAskPanel
                folderFilter={folderFilter}
                embeddingConsent={embeddingConsent}
                collections={config.collections ?? []}
                folders={config.folders}
                onSaveCollections={(collections) => saveConfig({ ...config, collections })}
                onNavigate={onNavigate}
                onOpenCitation={(path, page, highlightQuery) => {
                  if (onNavigate && /\.pdf$/i.test(path)) {
                    onNavigate("reader", {
                      files: [path],
                      targetPage: page ?? 1,
                      ...(highlightQuery ? { initialSearch: highlightQuery } : {}),
                    });
                  } else {
                    void openFile(path);
                  }
                }}
                disabled={busy}
              />
            </Suspense>

            {searchError ? (
              <Card className="p-4">
                <p className="text-xs" style={{ color: "var(--danger)" }}>
                  {searchError}
                </p>
              </Card>
            ) : null}

            {searching ? (
              <Card className="p-6 flex items-center justify-center gap-2 text-sm muted">
                <Spinner size={18} /> {t("vault.searching")}
              </Card>
            ) : result ? (
              result.indexMissing ? (
                <EmptyState
                  icon={<HardDrive size={22} />}
                  title={t("vault.indexMissing")}
                  hint={t("vault.indexMissingHint")}
                  action={
                    <Button size="sm" variant="primary" onClick={() => void startScan()} disabled={busy}>
                      {t("vault.indexNow")}
                    </Button>
                  }
                />
              ) : result.hits.length ? (
                <TabletMasterDetail
                  active={Boolean(hit)}
                  master={
                    <Card className="p-4 flex flex-col gap-3">
                      <div className="flex items-center gap-2 flex-wrap">
                        <Badge tone="accent">{t("vault.resultCount", { count: result.total })}</Badge>
                        <span className="text-xs muted">{t("vault.tookMs", { ms: result.tookMs })}</span>
                        {result.retrievalMode ? <Badge>{result.retrievalMode}</Badge> : null}
                      </div>
                      <div
                        className="flex flex-col gap-2"
                        data-testid="vault-hits"
                        data-total={result.total}
                        data-mode={result.retrievalMode ?? ""}
                      >
                        {result.hits.map((entry) => (
                          <HitRow
                            key={entry.documentId}
                            hit={entry}
                            active={hit?.documentId === entry.documentId}
                            onSelect={(next) => void selectHit(next)}
                          />
                        ))}
                      </div>
                      {result.total > limit ? (
                        <div
                          className="flex items-center justify-between pt-2 border-t"
                          style={{ borderColor: "var(--border)" }}
                        >
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={searching || offset === 0}
                            onClick={() => void runSearch(Math.max(0, offset - limit))}
                          >
                            <span aria-hidden="true">←</span> {t("vault.pagePrevious")}
                          </Button>
                          <span className="text-xs muted tabular-nums">
                            {offset + 1}–{Math.min(result.total, offset + result.hits.length)} / {result.total}
                          </span>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={searching || offset + limit >= result.total}
                            onClick={() => void runSearch(offset + limit)}
                          >
                            {t("vault.pageNext")} <span aria-hidden="true">→</span>
                          </Button>
                        </div>
                      ) : null}
                    </Card>
                  }
                  detail={
                    hit ? (
                      <Card className="p-4 flex flex-col gap-3">
                        <div className="flex items-center gap-2 flex-wrap">
                          <FileText size={15} className="muted" />
                          <span className="font-semibold text-[13.5px] truncate">{hit.fileName}</span>
                          <Badge>{hit.extension.toUpperCase()}</Badge>
                          <div className="ml-auto flex items-center gap-2">
                            <Button size="sm" icon={<ExternalLink size={14} />} onClick={() => void openFile(hit.path)}>
                              {t("common.openFile")}
                            </Button>
                            <IconButton label={t("common.close")} onClick={() => setHit(null)}>
                              <X size={15} />
                            </IconButton>
                          </div>
                        </div>
                        {previewLoading ? (
                          <div className="flex items-center gap-2 text-xs muted">
                            <Spinner size={14} /> {t("vault.previewLoading")}
                          </div>
                        ) : previewError ? (
                          <p className="text-xs" style={{ color: "var(--danger)" }}>
                            {previewError}
                          </p>
                        ) : preview ? (
                          <pre
                            data-testid="vault-preview"
                            className="text-xs whitespace-pre-wrap break-words max-h-[420px] overflow-auto p-3 rounded-lg"
                            style={{ background: "var(--surface-2)", color: "var(--text-1)" }}
                          >
                            {preview}
                          </pre>
                        ) : (
                          <p className="text-xs muted">{t("vault.previewEmpty")}</p>
                        )}
                      </Card>
                    ) : null
                  }
                />
              ) : (
                <EmptyState icon={<Search size={22} />} title={t("vault.noResults")} />
              )
            ) : !searchError ? (
              <EmptyState
                icon={<Search size={22} />}
                title={t("vault.searchEmpty")}
                hint={t("vault.searchEmptyHint")}
              />
            ) : null}
          </>
        }
        side={
          <>
            <Card className="p-4 flex flex-col gap-3">
              <Button
                variant="primary"
                size="lg"
                icon={busy ? <Spinner size={15} /> : <RefreshCw size={15} />}
                onClick={() => void startScan()}
                disabled={busy}
              >
                {busy ? t("vault.indexing") : t("vault.indexNow")}
              </Button>
              <div className="flex flex-col gap-2 pt-2 border-t" style={{ borderColor: "var(--border)" }}>
                <Checkbox checked={embeddingConsent} onChange={setEmbeddingConsent} label={t("ai.consentEmbedding")} />
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={busy || !embeddingConsent || !status?.indexed}
                  onClick={() => void buildSemanticIndex()}
                >
                  {t("vault.buildSemanticIndex")}
                </Button>
              </div>
              {busy ? (
                <Button variant="ghost" size="lg" onClick={cancelScan}>
                  {t("common.cancel")}
                </Button>
              ) : null}
              {(scanning || buildingIndex) && progress ? (
                <div className="flex flex-col gap-1.5">
                  <div className="flex items-center justify-between text-xs muted tabular-nums">
                    <span>
                      {progress.current} / {progress.total}
                    </span>
                    {percent !== null ? <span>{percent}%</span> : null}
                  </div>
                  <div className="progress-track">
                    <div className="progress-fill" style={{ width: `${percent ?? 8}%` }} />
                  </div>
                </div>
              ) : null}
              {scanError ? (
                <p className="text-xs" style={{ color: "var(--danger)" }}>
                  {scanError}
                </p>
              ) : null}
            </Card>

            <Card className="p-4 flex flex-col gap-3">
              <div className="flex items-center gap-2">
                <HardDrive size={16} className="muted" />
                <h3 className="font-semibold text-[13.5px]">{t("vault.statusTitle")}</h3>
                {busy ? (
                  <Badge tone="accent">
                    <span className="flex items-center gap-1">
                      <Spinner size={11} /> {t("vault.scanning")}
                    </span>
                  </Badge>
                ) : null}
              </div>
              {status ? (
                <div className="flex flex-col">
                  <Row label={t("vault.indexed")} value={status.indexed.toLocaleString()} />
                  <Row label={t("vault.folderCount")} value={status.folders} />
                  <Row label={t("vault.indexSize")} value={formatBytes(status.indexBytes)} />
                  <Row
                    label={t("vault.lastScan")}
                    value={status.lastScan ? formatDate(status.lastScan) : t("vault.neverScanned")}
                  />
                </div>
              ) : statusError ? (
                <p className="text-xs" style={{ color: "var(--danger)" }}>
                  {statusError}
                </p>
              ) : (
                <div className="flex items-center gap-2 text-xs muted">
                  <Spinner size={14} /> {t("common.loading")}
                </div>
              )}
              {status?.warnings.length ? (
                <div className="flex flex-col gap-1">
                  {status.warnings.map((warning, index) => (
                    <p key={index} className="text-xs flex items-start gap-1.5" style={{ color: "var(--warn)" }}>
                      <AlertTriangle size={12} className="shrink-0" style={{ marginTop: 2 }} /> {warning}
                    </p>
                  ))}
                </div>
              ) : null}
            </Card>

            <Card soft className="p-4 flex items-start gap-2 text-xs muted">
              <ShieldCheck size={14} className="shrink-0" style={{ marginTop: 2 }} />
              {t("vault.localNote")}
            </Card>
          </>
        }
      />

      {clearOpen ? (
        <Modal
          title={t("vault.clearConfirmTitle")}
          onClose={() => (!clearing ? setClearOpen(false) : undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setClearOpen(false)} disabled={clearing}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="danger"
                icon={clearing ? <Spinner size={14} /> : <Trash2 size={14} />}
                onClick={() => void clearVault()}
                disabled={clearing}
              >
                {t("vault.clearAction")}
              </Button>
            </>
          }
        >
          <p className="text-[13px] muted">{t("vault.clearConfirmBody")}</p>
          {android ? (
            <label className="checkbox mt-3">
              <input
                type="checkbox"
                checked={deleteImports}
                onChange={(event) => setDeleteImports(event.target.checked)}
              />
              <span>{t("vault.deleteImports")}</span>
            </label>
          ) : null}
        </Modal>
      ) : null}
    </Screen>
  );
}
