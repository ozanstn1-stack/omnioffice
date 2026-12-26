/**
 * Built-in Plugin Studio 3.0 example templates (API v3).
 * Every manifest validates strictly against `validateManifest` and executes
 * inside the isolated Web Worker sandbox with zero direct DOM/network access.
 */
import type { PluginManifest } from "./plugins";

export interface PluginStudioExample {
  id: string;
  labelKey: string;
  descriptionKey: string;
  manifest: PluginManifest;
  source: string;
}

export const PLUGIN_STUDIO_EXAMPLES: readonly PluginStudioExample[] = [
  {
    id: "example.tr-text-polish",
    labelKey: "plugins.studio.exTrPolish",
    descriptionKey: "plugins.studio.exTrPolishDesc",
    manifest: {
      id: "example.tr-text-polish",
      name: "Turkish Text Polish",
      version: "1.0.0",
      apiVersion: 3,
      compatibility: { app: ">=12.0.0" },
      permissions: ["read_document", "modify_document"],
      capabilities: ["command", "document-read", "document-write", "log"],
      commands: [
        {
          id: "polish",
          title: "Normalize Turkish spacing",
          description: "Collapses repeated spaces and fixes punctuation spacing.",
        },
      ],
    },
    source: `self.onPluginMessage = async (msg) => {
  if (msg.kind !== "command" || msg.command !== "polish") return null;
  const text = await self.host.doc.getText("document");
  const edits = [];
  if (text.includes("  ")) edits.push({ find: "  ", replace: " " });
  if (text.includes(" ,")) edits.push({ find: " ,", replace: "," });
  if (text.includes(" .")) edits.push({ find: " .", replace: "." });
  if (edits.length === 0) {
    await self.host.log("No spacing issues detected.");
    return { applied: 0, message: "Clean" };
  }
  const res = await self.host.doc.applyEdits(edits);
  await self.host.log("Applied edits: " + res.applied);
  return res;
};
`,
  },
  {
    id: "example.calc-invoice-audit",
    labelKey: "plugins.studio.exInvoiceAudit",
    descriptionKey: "plugins.studio.exInvoiceAuditDesc",
    manifest: {
      id: "example.calc-invoice-audit",
      name: "Invoice & Doc Audit",
      version: "1.0.0",
      apiVersion: 3,
      compatibility: { app: ">=12.0.0" },
      permissions: ["read_document", "storage"],
      capabilities: ["command", "document-read", "doc-meta", "storage", "log"],
      commands: [
        {
          id: "audit",
          title: "Audit active document",
          description: "Summarizes word count, KDV mentions, and persists run history.",
        },
      ],
    },
    source: `self.onPluginMessage = async (msg) => {
  if (msg.kind !== "command" || msg.command !== "audit") return null;
  const meta = await self.host.doc.getMeta();
  const text = await self.host.doc.getText("document");
  const kdvMatches = text.match(/KDV|VAT/gi) || [];
  const prevRuns = Number((await self.host.storage.get("runCount")) || 0);
  const nextRuns = prevRuns + 1;
  await self.host.storage.set("runCount", nextRuns);
  await self.host.log("Audit #" + nextRuns + " for " + meta.title);
  return {
    title: meta.title,
    kind: meta.kind,
    wordCount: meta.wordCount,
    vatMentions: kdvMatches.length,
    runCount: nextRuns
  };
};
`,
  },
  {
    id: "example.note-snippets",
    labelKey: "plugins.studio.exSnippets",
    descriptionKey: "plugins.studio.exSnippetsDesc",
    manifest: {
      id: "example.note-snippets",
      name: "Quick Snippets",
      version: "1.0.0",
      apiVersion: 3,
      compatibility: { app: ">=12.0.0" },
      permissions: ["storage", "clipboard"],
      capabilities: ["command", "storage", "clipboard", "log"],
      commands: [
        {
          id: "save-default",
          title: "Save greeting snippet",
          description: "Stores a reusable Turkish sign-off in scoped plugin storage.",
        },
        {
          id: "copy-default",
          title: "Copy greeting snippet",
          description: "Copies the stored snippet to the clipboard.",
        },
      ],
    },
    source: `self.onPluginMessage = async (msg) => {
  if (msg.kind !== "command") return null;
  if (msg.command === "save-default") {
    const snippet = "Saygılarımızla,\\nOmniOffice Ekibi";
    await self.host.storage.set("greeting", snippet);
    const keys = await self.host.storage.keys();
    await self.host.log("Stored keys: " + keys.join(", "));
    return { saved: true, keys };
  }
  if (msg.command === "copy-default") {
    const value = (await self.host.storage.get("greeting")) || "Saygılarımızla,";
    await self.host.clipboard.write(String(value));
    await self.host.log("Copied snippet to clipboard.");
    return { copied: String(value) };
  }
  return null;
};
`,
  },
];
