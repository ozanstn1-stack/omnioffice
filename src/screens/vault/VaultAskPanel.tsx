import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { FileText, FolderPlus, RotateCcw, Sparkles, Square, Trash2 } from "lucide-react";
import { Badge, Button, Card, Checkbox, Field, Spinner, TextInput } from "../../components/ui";
import { OptionCard } from "../../components/layout";
import { useT } from "../../lib/i18n";
import { cancelJob, toAppError } from "../../lib/api";
import type { Navigate } from "../../lib/nav";
import { call } from "../../lib/typed-call";
import type { VaultCollection_Serialize as VaultCollection } from "../../lib/generated/specta";
import { openExcerptInWriter } from "../reader/reader-ai-export";
import {
  formatVaultConversationMarkdown,
  pickCitationQuery,
  type VaultCitationItem,
  type VaultConversationTurn,
} from "./vault-report";

export type VaultAskCitationView = VaultCitationItem;

interface VaultChunkEvent {
  requestId: string;
  delta: string;
}

export function VaultAskPanel({
  folderFilter,
  embeddingConsent,
  onOpenCitation,
  disabled = false,
  collections = [],
  folders = [],
  onSaveCollections,
  onNavigate,
}: {
  folderFilter: string;
  embeddingConsent: boolean;
  onOpenCitation: (path: string, page: number | null, highlightQuery?: string) => void;
  disabled?: boolean;
  collections?: VaultCollection[];
  folders?: string[];
  onSaveCollections?: (next: VaultCollection[]) => void | Promise<void>;
  onNavigate?: Navigate;
}) {
  const t = useT();
  const [question, setQuestion] = useState("");
  const [consent, setConsent] = useState(false);
  const [asking, setAsking] = useState(false);
  const [streamAnswer, setStreamAnswer] = useState("");
  const [turns, setTurns] = useState<VaultConversationTurn[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [emptySources, setEmptySources] = useState(false);
  const [activeCollectionId, setActiveCollectionId] = useState("");
  const [addingCollection, setAddingCollection] = useState(false);
  const [colName, setColName] = useState("");
  const [colFolders, setColFolders] = useState<string[]>([]);
  const [colTags, setColTags] = useState("");
  const activeReq = useRef<string | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<VaultChunkEvent>("ai-vault-chunk", (event) => {
      if (activeReq.current && event.payload.requestId === activeReq.current) {
        setStreamAnswer((prev) => prev + event.payload.delta);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  const activeCollection = collections.find((c) => c.id === activeCollectionId);

  const submit = async () => {
    const trimmed = question.trim();
    if (!trimmed || !consent || asking) return;
    const reqId = `vault-ask-${Date.now()}`;
    activeReq.current = reqId;
    setAsking(true);
    setStreamAnswer("");
    setError(null);
    setEmptySources(false);

    const history = turns.flatMap((turn) => [
      { role: "user", content: turn.question },
      ...(turn.answer.trim() ? [{ role: "assistant", content: turn.answer }] : []),
    ]);

    try {
      const response = await call((c) =>
        c.aiAskVault({
          question: trimmed,
          maxSources: 6,
          folderFilter: folderFilter.trim() || null,
          collectionId: activeCollectionId || null,
          history,
          requestId: reqId,
          consent: true,
          embeddingConsent,
        }),
      );
      if (activeReq.current !== reqId) return;
      if (!response.answer && response.citations.length === 0) {
        setEmptySources(true);
      } else {
        setTurns((prev) => [
          ...prev,
          {
            question: trimmed,
            answer: response.answer,
            citations: response.citations,
            model: response.model,
            mode: response.retrievalMode,
          },
        ]);
        setQuestion("");
      }
      setStreamAnswer("");
    } catch (caught) {
      if (activeReq.current === reqId) {
        const appErr = toAppError(caught);
        if (appErr.code !== "cancelled") setError(appErr.message);
      }
    } finally {
      if (activeReq.current === reqId) {
        activeReq.current = null;
        setAsking(false);
      }
    }
  };

  const stop = () => {
    const reqId = activeReq.current;
    if (!reqId) return;
    activeReq.current = null;
    setAsking(false);
    setStreamAnswer("");
    void cancelJob(reqId).catch(() => undefined);
  };

  const saveNewCollection = () => {
    const name = colName.trim();
    if (!name || !onSaveCollections) return;
    const tags = colTags
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const created: VaultCollection = {
      id: `col-${Date.now()}`,
      name,
      folders: colFolders,
      tags,
    };
    void onSaveCollections([...collections, created]);
    setActiveCollectionId(created.id);
    setColName("");
    setColFolders([]);
    setColTags("");
    setAddingCollection(false);
  };

  const removeActiveCollection = () => {
    if (!activeCollectionId || !onSaveCollections) return;
    void onSaveCollections(collections.filter((c) => c.id !== activeCollectionId));
    setActiveCollectionId("");
  };

  const exportToWriter = () => {
    if (!onNavigate || turns.length === 0) return;
    const md = formatVaultConversationMarkdown(turns, activeCollection?.name);
    const firstPath = turns.flatMap((turn) => turn.citations)[0]?.path ?? "vault-report.md";
    openExcerptInWriter(firstPath, md, 1, onNavigate);
  };

  return (
    <OptionCard title={t("vault.ask.title")}>
      {onSaveCollections || collections.length > 0 ? (
        <div className="flex flex-col gap-2 mb-3">
          <div className="flex items-center gap-2 flex-wrap">
            <select
              className="input input-sm"
              aria-label={t("vault.ask.collection")}
              value={activeCollectionId}
              onChange={(e) => setActiveCollectionId(e.target.value)}
            >
              <option value="">{t("vault.ask.allVault")}</option>
              {collections.map((col) => (
                <option key={col.id} value={col.id}>
                  {col.name}
                </option>
              ))}
            </select>
            {onSaveCollections ? (
              <Button
                size="sm"
                variant="ghost"
                icon={<FolderPlus size={13} />}
                onClick={() => setAddingCollection((v) => !v)}
              >
                {t("vault.ask.addCollection")}
              </Button>
            ) : null}
            {activeCollectionId && onSaveCollections ? (
              <Button
                size="sm"
                variant="ghost"
                icon={<Trash2 size={13} />}
                aria-label={t("vault.ask.deleteCollection")}
                onClick={removeActiveCollection}
              />
            ) : null}
          </div>

          {addingCollection && onSaveCollections ? (
            <Card className="p-3 flex flex-col gap-2">
              <Field label={t("vault.ask.collectionName")}>
                <TextInput value={colName} onChange={(e) => setColName(e.target.value)} />
              </Field>
              {folders.length > 0 ? (
                <div className="flex flex-col gap-1">
                  <span className="text-xs muted">{t("vault.ask.collectionFolders")}</span>
                  {folders.map((folder) => (
                    <Checkbox
                      key={folder}
                      checked={colFolders.includes(folder)}
                      onChange={(checked) =>
                        setColFolders((prev) =>
                          checked ? [...new Set([...prev, folder])] : prev.filter((f) => f !== folder),
                        )
                      }
                      label={folder}
                    />
                  ))}
                </div>
              ) : null}
              <Field label={t("vault.ask.collectionTags")}>
                <TextInput
                  value={colTags}
                  onChange={(e) => setColTags(e.target.value)}
                  placeholder={t("vault.ask.collectionTagsPlaceholder")}
                />
              </Field>
              <div className="flex items-center gap-2">
                <Button size="sm" variant="primary" disabled={!colName.trim()} onClick={saveNewCollection}>
                  {t("common.save")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setAddingCollection(false)}>
                  {t("common.cancel")}
                </Button>
              </div>
            </Card>
          ) : null}
        </div>
      ) : null}

      <form
        className="flex flex-col gap-3"
        data-testid="vault-ask-form"
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <p className="text-xs muted">{t("vault.ask.hint")}</p>
        <div className="flex items-end gap-2">
          <Field label={t("vault.ask.question")} className="flex-1">
            <TextInput
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
              placeholder={t("vault.ask.placeholder")}
              disabled={disabled}
            />
          </Field>
          {asking ? (
            <Button type="button" variant="danger" icon={<Square size={13} />} onClick={stop}>
              {t("vault.ask.stop")}
            </Button>
          ) : (
            <Button
              type="submit"
              variant="primary"
              icon={<Sparkles size={14} />}
              disabled={disabled || !question.trim() || !consent}
            >
              {t("vault.ask.submit")}
            </Button>
          )}
        </div>
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <Checkbox checked={consent} onChange={setConsent} label={t("vault.ask.consent")} />
          {turns.length > 0 ? (
            <div className="flex items-center gap-1.5">
              {onNavigate ? (
                <Button size="sm" variant="ghost" icon={<FileText size={13} />} onClick={exportToWriter}>
                  {t("vault.ask.exportWriter")}
                </Button>
              ) : null}
              <Button
                size="sm"
                variant="ghost"
                icon={<RotateCcw size={13} />}
                onClick={() => {
                  setTurns([]);
                  setStreamAnswer("");
                  setEmptySources(false);
                }}
              >
                {t("vault.ask.newChat")}
              </Button>
            </div>
          ) : null}
        </div>
      </form>

      {error ? (
        <p className="text-xs mt-2" style={{ color: "var(--danger)" }}>
          {error}
        </p>
      ) : null}

      {turns.length > 0 ? (
        <div className="flex flex-col gap-3 mt-3" data-testid="vault-ask-answer">
          {turns.map((turn, tIdx) => (
            <Card key={tIdx} className="p-3 flex flex-col gap-2">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <span className="text-xs font-semibold">{turn.question}</span>
                {turn.model ? (
                  <div className="flex items-center gap-1.5">
                    <Badge>{turn.model}</Badge>
                    {turn.mode ? <Badge tone="accent">{turn.mode}</Badge> : null}
                  </div>
                ) : null}
              </div>
              <p className="text-sm whitespace-pre-wrap leading-relaxed" style={{ color: "var(--text-1)" }}>
                {turn.answer}
              </p>
              {turn.citations.length > 0 ? (
                <div className="flex flex-wrap gap-1.5" data-testid="vault-ask-citations">
                  {turn.citations.map((cit, index) => (
                    <button
                      key={`${cit.documentId}-${index}`}
                      type="button"
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md border text-xs hover:opacity-85 transition-opacity"
                      style={{ borderColor: "var(--border)", background: "var(--surface-2)", color: "var(--text-1)" }}
                      onClick={() => onOpenCitation(cit.path, cit.page, pickCitationQuery(cit.snippet))}
                      title={cit.snippet}
                    >
                      <FileText size={12} aria-hidden />
                      <span className="font-semibold">[{index + 1}]</span>
                      <span className="truncate max-w-[180px]">{cit.fileName}</span>
                      {cit.page ? <span className="muted">· s. {cit.page}</span> : null}
                    </button>
                  ))}
                </div>
              ) : null}
            </Card>
          ))}
        </div>
      ) : null}

      {asking ? (
        <div className="mt-3">
          {streamAnswer ? (
            <Card className="p-3">
              <p className="text-sm whitespace-pre-wrap leading-relaxed" style={{ color: "var(--text-1)" }}>
                {streamAnswer}
              </p>
            </Card>
          ) : (
            <div className="flex items-center gap-2 text-xs muted">
              <Spinner size={14} /> {t("vault.ask.thinking")}
            </div>
          )}
        </div>
      ) : emptySources && turns.length === 0 ? (
        <p className="text-xs muted mt-3">{t("vault.ask.noSources")}</p>
      ) : null}
    </OptionCard>
  );
}
