/**
 * Lazy-loaded Plugin Studio 3.0 interactive playground.
 * Provides built-in API v3 examples, live manifest validation, JS editor,
 * 5-second timeout Dry-Run Sandbox with simulated document/storage, JSON
 * bundle export, and one-click installation into OmniOffice.
 */
import { useMemo, useState } from "react";
import { Download, Play, PlusCircle, Terminal } from "lucide-react";
import { Badge, Card } from "../../components/ui";
import { useT } from "../../lib/i18n";
import { PLUGIN_STUDIO_EXAMPLES } from "../../lib/plugin-examples";
import {
  PluginHost,
  PluginRuntime,
  createMemoryPluginKvStore,
  pluginTransport,
  validateManifest,
} from "../../lib/plugins";
import { useToasts } from "../../lib/store";

export const PLAYGROUND_TIMEOUT_MS = 5_000;

export function PluginPlayground({ onInstalled }: { onInstalled: () => void | Promise<void> }) {
  const t = useT();
  const pushToast = useToasts((s) => s.push);
  const initial = PLUGIN_STUDIO_EXAMPLES[0]!;
  const [selectedId, setSelectedId] = useState(initial.id);
  const [manifestText, setManifestText] = useState(() => JSON.stringify(initial.manifest, null, 2));
  const [sourceText, setSourceText] = useState(initial.source);
  const [sampleDoc, setSampleDoc] = useState("Merhaba  dunya , bu ornek  KDV %20 faturasidir .");
  const [commandId, setCommandId] = useState(initial.manifest.commands[0]?.id ?? "");
  const [running, setRunning] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [output, setOutput] = useState<string | null>(null);
  const [runError, setRunError] = useState<string | null>(null);

  const validation = useMemo(() => {
    try {
      const parsed = JSON.parse(manifestText) as unknown;
      return validateManifest(parsed);
    } catch (err) {
      return { ok: false as const, error: err instanceof Error ? err.message : "Invalid JSON" };
    }
  }, [manifestText]);

  const loadExample = (id: string) => {
    const example = PLUGIN_STUDIO_EXAMPLES.find((ex) => ex.id === id);
    if (!example) return;
    setSelectedId(example.id);
    setManifestText(JSON.stringify(example.manifest, null, 2));
    setSourceText(example.source);
    setCommandId(example.manifest.commands[0]?.id ?? "");
    setLogs([]);
    setOutput(null);
    setRunError(null);
  };

  const handleDryRun = async () => {
    if (!validation.ok) {
      setRunError(validation.error);
      return;
    }
    const targetCmd = commandId.trim() || validation.manifest.commands[0]?.id;
    if (!targetCmd) {
      setRunError(t("plugins.noCommands"));
      return;
    }
    setRunning(true);
    setLogs([]);
    setOutput(null);
    setRunError(null);
    const collectedLogs: string[] = [];
    let workingText = sampleDoc;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const host = new PluginHost(validation.manifest, {
      transport: pluginTransport(),
      readDocument: () => ({ kind: "writer", title: "Sandbox Document", text: workingText, model: { blocks: [] } }),
      applyTextEdits: (edits) => {
        let applied = 0;
        for (const edit of edits) {
          if (workingText.includes(edit.find)) {
            workingText = workingText.split(edit.find).join(edit.replace);
            applied += 1;
          }
        }
        return applied;
      },
      storage: createMemoryPluginKvStore(),
      clipboard: {
        read: async () => "",
        write: async (text) => {
          collectedLogs.push(`[clipboard] ${text}`);
        },
      },
      notify: (msg) => collectedLogs.push(`[notify] ${msg}`),
      log: (msg) => collectedLogs.push(msg),
    });
    const runtime = new PluginRuntime({ manifest: validation.manifest, source: sourceText, host });
    try {
      const result = await Promise.race([
        runtime.run("command.run", { command: targetCmd }),
        new Promise<never>((_, reject) => {
          timer = setTimeout(() => reject(new Error(t("plugins.studio.timeout"))), PLAYGROUND_TIMEOUT_MS);
        }),
      ]);
      setLogs(collectedLogs);
      setOutput(JSON.stringify(result, null, 2) ?? "null");
      if (workingText !== sampleDoc) setSampleDoc(workingText);
    } catch (err) {
      setLogs(collectedLogs);
      setRunError(err instanceof Error ? err.message : String(err));
    } finally {
      if (timer) clearTimeout(timer);
      runtime.dispose();
      setRunning(false);
    }
  };

  const handleExportBundle = () => {
    if (!validation.ok) return;
    const bundle = JSON.stringify({ manifest: validation.manifest, source: sourceText }, null, 2);
    const blob = new Blob([bundle], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = `${validation.manifest.id}.omnioffice-plugin.json`;
    anchor.click();
    URL.revokeObjectURL(url);
  };

  const handleInstall = async () => {
    if (!validation.ok) return;
    setInstalling(true);
    try {
      await pluginTransport().install(manifestText, sourceText);
      await onInstalled();
      pushToast({ kind: "success", title: validation.manifest.name, detail: t("plugins.studio.installed") });
    } catch (err) {
      setRunError(err instanceof Error ? err.message : String(err));
    } finally {
      setInstalling(false);
    }
  };

  return (
    <div className="stack" style={{ gap: 12 }} data-testid="plugin-playground">
      <Card soft>
        <div className="row" style={{ flexWrap: "wrap", gap: 8, alignItems: "center" }}>
          <strong>{t("plugins.studio.examples")}</strong>
          {PLUGIN_STUDIO_EXAMPLES.map((example) => (
            <button
              key={example.id}
              type="button"
              className={`btn ${selectedId === example.id ? "btn-primary" : "btn-soft"}`}
              onClick={() => loadExample(example.id)}
            >
              {t(example.labelKey)}
            </button>
          ))}
        </div>
      </Card>

      <div className="grid" style={{ gridTemplateColumns: "1fr 1fr", gap: 12 }}>
        <Card>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center", marginBottom: 6 }}>
            <strong>{t("plugins.studio.manifest")}</strong>
            <Badge tone={validation.ok ? "ok" : "danger"}>
              {validation.ok ? t("plugins.studio.valid") : t("plugins.studio.invalid")}
            </Badge>
          </div>
          <textarea
            className="input"
            aria-label={t("plugins.studio.manifest")}
            value={manifestText}
            onChange={(e) => setManifestText(e.target.value)}
            rows={14}
            style={{ width: "100%", fontFamily: "monospace", fontSize: 12 }}
          />
          {!validation.ok ? (
            <p className="small" style={{ color: "var(--danger, #b91c1c)", marginTop: 6 }}>
              {validation.error}
            </p>
          ) : null}
        </Card>

        <Card>
          <strong style={{ display: "block", marginBottom: 6 }}>{t("plugins.studio.source")}</strong>
          <textarea
            className="input"
            aria-label={t("plugins.studio.source")}
            value={sourceText}
            onChange={(e) => setSourceText(e.target.value)}
            rows={14}
            style={{ width: "100%", fontFamily: "monospace", fontSize: 12 }}
          />
        </Card>
      </div>

      <Card>
        <div className="row" style={{ flexWrap: "wrap", gap: 8, alignItems: "center", marginBottom: 8 }}>
          <strong>{t("plugins.studio.sandboxDoc")}</strong>
          <span className="spacer" />
          <input
            type="text"
            className="input"
            value={commandId}
            onChange={(e) => setCommandId(e.target.value)}
            aria-label={t("plugins.studio.commandId")}
            style={{ width: 150, fontSize: 12 }}
          />
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleDryRun()}
            disabled={!validation.ok || running}
          >
            <Play size={13} /> {t("plugins.studio.dryRun")}
          </button>
          <button type="button" className="btn btn-soft" onClick={handleExportBundle} disabled={!validation.ok}>
            <Download size={13} /> {t("plugins.studio.export")}
          </button>
          <button
            type="button"
            className="btn btn-soft"
            onClick={() => void handleInstall()}
            disabled={!validation.ok || installing}
          >
            <PlusCircle size={13} /> {t("plugins.studio.install")}
          </button>
        </div>
        <textarea
          className="input"
          aria-label={t("plugins.studio.sandboxDoc")}
          value={sampleDoc}
          onChange={(e) => setSampleDoc(e.target.value)}
          rows={3}
          style={{ width: "100%", fontSize: 12 }}
        />

        {(output !== null || runError !== null || logs.length > 0) && (
          <div style={{ marginTop: 10 }}>
            <div className="row" style={{ alignItems: "center", gap: 6, marginBottom: 4 }}>
              <Terminal size={13} />
              <strong className="small">{t("plugins.studio.console")}</strong>
            </div>
            {runError ? (
              <p className="small" style={{ color: "var(--danger, #b91c1c)" }}>
                {runError}
              </p>
            ) : null}
            {output !== null ? (
              <pre
                className="small"
                style={{
                  background: "var(--bg-soft)",
                  padding: 8,
                  borderRadius: 6,
                  overflowX: "auto",
                  marginBottom: 6,
                }}
              >
                {output}
              </pre>
            ) : null}
            {logs.length > 0 ? (
              <div className="stack">
                {logs.map((line, idx) => (
                  <span key={`${idx}-${line}`} className="muted small" style={{ fontFamily: "monospace" }}>
                    {line}
                  </span>
                ))}
              </div>
            ) : null}
          </div>
        )}
      </Card>
    </div>
  );
}
