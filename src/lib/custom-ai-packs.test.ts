import { beforeEach, describe, expect, it } from "vitest";
import { verifyTaskPackOutput } from "./ai-task-packs";
import {
  CUSTOM_AI_PACKS_KEY,
  deleteCustomAiPack,
  exportCustomAiPacksJson,
  importCustomAiPacksJson,
  loadCustomAiPacks,
  saveCustomAiPack,
  toRuntimeTaskPack,
} from "./custom-ai-packs";

describe("Custom AI packs", () => {
  beforeEach(() => {
    window.localStorage.removeItem(CUSTOM_AI_PACKS_KEY);
  });

  it("saves, exports, imports, verifies output, and deletes custom packs", () => {
    const pack = {
      id: "custom-risk",
      title: "Risk Scan",
      description: "Extracts key risks",
      prompt: "Find top risks in the document and return JSON.",
      fields: [
        { name: "summary", type: "string" as const },
        { name: "risks", type: "array" as const, itemType: "string" as const },
      ],
    };
    expect(saveCustomAiPack(pack)).toHaveLength(1);
    const json = exportCustomAiPacksJson();
    window.localStorage.removeItem(CUSTOM_AI_PACKS_KEY);
    expect(loadCustomAiPacks()).toHaveLength(0);
    expect(importCustomAiPacksJson(json)).toHaveLength(1);

    const runtime = toRuntimeTaskPack(pack);
    expect(verifyTaskPackOutput(runtime, '{"summary":"ok","risks":["r1"]}').ok).toBe(true);
    expect(verifyTaskPackOutput(runtime, '{"summary":"ok"}').ok).toBe(false);
    expect(deleteCustomAiPack("custom-risk")).toHaveLength(0);
  });
});
