import { describe, expect, it } from "vitest";
import { PLUGIN_STUDIO_EXAMPLES } from "./plugin-examples";
import {
  MAX_PLUGIN_STORAGE_BYTES,
  MAX_PLUGIN_STORAGE_KEYS,
  PLUGIN_API_VERSION,
  PLUGIN_WORKER_BOOTSTRAP,
  PluginHost,
  createMemoryPluginKvStore,
  validateManifest,
  type PluginManifest,
  type PluginTransport,
} from "./plugins";

const NOOP_TRANSPORT: PluginTransport = {
  list: async () => [],
  readSource: async () => "",
  install: async () => {
    throw new Error("unused");
  },
  installFromDialog: async () => null,
  installSample: async () => {
    throw new Error("unused");
  },
  remove: async () => undefined,
  readFile: async () => "",
  writeFile: async () => undefined,
  httpRequest: async () => ({ status: 200, body: "", truncated: false }),
};

function v3Manifest(overrides: Partial<PluginManifest> = {}): PluginManifest {
  return {
    id: "test.v3-plugin",
    name: "V3 Plugin",
    version: "1.0.0",
    apiVersion: 3,
    compatibility: { app: ">=12.0.0" },
    permissions: ["read_document", "storage"],
    capabilities: ["command", "document-read", "doc-meta", "storage"],
    commands: [{ id: "run", title: "Run" }],
    ...overrides,
  };
}

describe("Plugin Studio 3.0 (API v3)", () => {
  it("exposes apiVersion 3, doc.getMeta, and storage in the worker bootstrap", () => {
    expect(PLUGIN_API_VERSION).toBe(3);
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain("apiVersion: 3");
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain('callHost("doc.getMeta"');
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain('callHost("storage.get"');
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain('callHost("storage.set"');
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain('callHost("storage.remove"');
    expect(PLUGIN_WORKER_BOOTSTRAP).toContain('callHost("storage.keys"');
  });

  it("enforces apiVersion >= 3 and permission coupling for storage and doc-meta", () => {
    expect(validateManifest(v3Manifest({ apiVersion: 2 })).ok).toBe(false);
    expect(
      validateManifest(
        v3Manifest({
          permissions: ["read_document"],
          capabilities: ["command", "storage"],
        }),
      ).ok,
    ).toBe(false);
    expect(
      validateManifest(
        v3Manifest({
          permissions: ["storage"],
          capabilities: ["command", "doc-meta"],
        }),
      ).ok,
    ).toBe(false);
  });

  it("validates all 3 built-in Plugin Studio examples against API v3", () => {
    expect(PLUGIN_STUDIO_EXAMPLES.length).toBe(3);
    for (const example of PLUGIN_STUDIO_EXAMPLES) {
      const result = validateManifest(example.manifest);
      expect(result.ok, `${example.id}: ${result.ok ? "" : result.error}`).toBe(true);
    }
  });

  it("serves doc.getMeta and isolates scoped KV storage with key and size caps", async () => {
    const kv = createMemoryPluginKvStore();
    const hostA = new PluginHost(v3Manifest({ id: "plugin.alpha" }), {
      transport: NOOP_TRANSPORT,
      storage: kv,
      readDocument: () => ({
        kind: "writer",
        title: "Sozlesme.docx",
        text: "Bir iki uc dort",
        model: {},
      }),
    });
    const hostB = new PluginHost(v3Manifest({ id: "plugin.beta" }), {
      transport: NOOP_TRANSPORT,
      storage: kv,
    });

    const meta = await hostA.handle("doc.getMeta", {});
    expect(meta).toEqual({ kind: "writer", title: "Sozlesme.docx", charCount: 15, wordCount: 4 });

    await hostA.handle("storage.set", { key: "counter", value: 42 });
    expect(await hostA.handle("storage.get", { key: "counter" })).toBe(42);
    expect(await hostB.handle("storage.get", { key: "counter" })).toBeNull();
    expect(await hostA.handle("storage.keys", {})).toEqual(["counter"]);

    await expect(hostA.handle("storage.set", { key: "bad key!", value: 1 })).rejects.toThrow(/Invalid storage key/);

    await hostA.handle("storage.remove", { key: "counter" });
    expect(await hostA.handle("storage.keys", {})).toEqual([]);

    for (let i = 0; i < MAX_PLUGIN_STORAGE_KEYS; i += 1) {
      await hostA.handle("storage.set", { key: `k_${i}`, value: i });
    }
    await expect(hostA.handle("storage.set", { key: "overflow", value: 1 })).rejects.toThrow(/key limit/);

    await expect(
      hostB.handle("storage.set", { key: "huge", value: "x".repeat(MAX_PLUGIN_STORAGE_BYTES) }),
    ).rejects.toThrow(/size limit/);
  });
});
