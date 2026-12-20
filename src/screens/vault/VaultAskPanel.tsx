import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Sparkles, Square, FileText } from "lucide-react";
import { Badge, Button, Card, Checkbox, Field, Spinner, TextInput } from "../../components/ui";
import { OptionCard } from "../../components/layout";
import { useT } from "../../lib/i18n";
import { cancelJob, toAppError } from "../../lib/api";
import { call } from "../../lib/typed-call";

export interface VaultAskCitationView {
  documentId: string;
  path: string;
  fileName: string;
  page: number | null;
  matchLabel: string;
  snippet: string;
  score: number | null;
}

interface VaultChunkEvent {
  requestId: string;
  delta: string;
}

export function VaultAskPanel({
  folderFilter,
  embeddingConsent,
  onOpenCitation,
  disabled = false,
}: {
  folderFilter: string;
  embeddingConsent: boolean;
  onOpenCitation: (path: string, page: number | null) => void;
  disabled?: boolean;
}) {
  const t = useT();
  const [question, setQuestion] = useState("");
  const [consent, setConsent] = useState(false);
  const [asking, setAsking] = useState(false);
  const [answer, setAnswer] = useState("");
  const [citations, setCitations] = useState<VaultAskCitationView[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [meta, setMeta] = useState<{ model: string; mode: string } | null>(null);
  const activeReq = useRef<string | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<VaultChunkEvent>("ai-vault-chunk", (event) => {
      if (activeReq.current && event.payload.requestId === activeReq.current) {
        setAnswer((prev) => prev + event.payload.delta);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  const submit = async () => {
    const trimmed = question.trim();
    if (!trimmed || !consent || asking) return;
    const reqId = `vault-ask-${Date.now()}`;
    activeReq.current = reqId;
    setAsking(true);
    setAnswer("");
    setCitations([]);
    setError(null);
    setMeta(null);
    try {
      const response = await call((c) =>
        c.aiAskVault({
          question: trimmed,
          maxSources: 6,
          folderFilter: folderFilter.trim() || null,
          requestId: reqId,
          consent: true,
          embeddingConsent,
        }),
      );
      if (activeReq.current !== reqId) return;
      setAnswer(response.answer);
      setCitations(response.citations);
      setMeta({ model: response.model, mode: response.retrievalMode });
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
    void cancelJob(reqId).catch(() => undefined);
  };

  return (
    <OptionCard title={t("vault.ask.title")}>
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
        <Checkbox checked={consent} onChange={setConsent} label={t("vault.ask.consent")} />
      </form>

      {error ? (
        <p className="text-xs mt-2" style={{ color: "var(--danger)" }}>
          {error}
        </p>
      ) : null}

      {asking && !answer ? (
        <div className="flex items-center gap-2 text-xs muted mt-3">
          <Spinner size={14} /> {t("vault.ask.thinking")}
        </div>
      ) : null}

      {answer ? (
        <div data-testid="vault-ask-answer" className="mt-3">
          <Card className="p-3 flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span className="text-xs font-semibold">{t("vault.ask.answerTitle")}</span>
              {meta?.model ? (
                <div className="flex items-center gap-1.5">
                  <Badge>{meta.model}</Badge>
                  {meta.mode ? <Badge tone="accent">{meta.mode}</Badge> : null}
                </div>
              ) : null}
            </div>
            <p className="text-sm whitespace-pre-wrap leading-relaxed" style={{ color: "var(--text-1)" }}>
              {answer}
            </p>
          </Card>
        </div>
      ) : !asking && meta && citations.length === 0 ? (
        <p className="text-xs muted mt-3">{t("vault.ask.noSources")}</p>
      ) : null}

      {citations.length > 0 ? (
        <div className="flex flex-wrap gap-1.5 mt-3" data-testid="vault-ask-citations">
          {citations.map((cit, index) => (
            <button
              key={`${cit.documentId}-${index}`}
              type="button"
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md border text-xs hover:opacity-85 transition-opacity"
              style={{ borderColor: "var(--border)", background: "var(--surface-2)", color: "var(--text-1)" }}
              onClick={() => onOpenCitation(cit.path, cit.page)}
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
    </OptionCard>
  );
}
