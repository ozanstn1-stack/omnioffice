/** User-authored custom AI prompt packs stored locally with strict JSON validation. */
import type { FieldSpec, FieldType, TaskPack } from "./ai-task-packs";

export const CUSTOM_AI_PACKS_KEY = "omnioffice.ai.customPacks.v1";

export interface CustomAiPack {
  id: string;
  title: string;
  description: string;
  prompt: string;
  fields: FieldSpec[];
}

const VALID_TYPES = new Set<FieldType>(["string", "number", "array"]);
const MAX_CUSTOM_PACKS = 50;

function validField(raw: unknown): FieldSpec | null {
  if (!raw || typeof raw !== "object") return null;
  const f = raw as Partial<FieldSpec>;
  if (typeof f.name !== "string" || !/^[a-zA-Z_][a-zA-Z0-9_]{0,40}$/.test(f.name.trim())) return null;
  if (typeof f.type !== "string" || !VALID_TYPES.has(f.type as FieldType)) return null;
  const spec: FieldSpec = { name: f.name.trim(), type: f.type as FieldType };
  if (f.optional === true) spec.optional = true;
  if (f.type === "string" && Array.isArray(f.values)) {
    const vals = f.values.filter((v): v is string => typeof v === "string" && v.trim().length > 0);
    if (vals.length > 0) spec.values = vals;
  }
  if (f.type === "array" && (f.itemType === "string" || f.itemType === "number")) {
    spec.itemType = f.itemType;
  } else if (f.type === "array" && Array.isArray(f.items)) {
    spec.items = f.items.map(validField).filter((i): i is FieldSpec => i !== null);
  }
  return spec;
}

export function validateCustomAiPack(raw: unknown): CustomAiPack | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Partial<CustomAiPack>;
  if (typeof obj.title !== "string" || !obj.title.trim()) return null;
  if (typeof obj.prompt !== "string" || obj.prompt.trim().length < 5) return null;
  const fields = Array.isArray(obj.fields)
    ? obj.fields.map(validField).filter((f): f is FieldSpec => f !== null)
    : [];
  if (fields.length === 0) return null;
  const id =
    typeof obj.id === "string" && obj.id.trim().startsWith("custom-")
      ? obj.id.trim()
      : `custom-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
  return {
    id,
    title: obj.title.trim().slice(0, 80),
    description: typeof obj.description === "string" ? obj.description.trim().slice(0, 240) : "",
    prompt: obj.prompt.trim().slice(0, 4000),
    fields,
  };
}

export function loadCustomAiPacks(): CustomAiPack[] {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(CUSTOM_AI_PACKS_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.map(validateCustomAiPack).filter((p): p is CustomAiPack => p !== null);
  } catch {
    return [];
  }
}

function persistCustomPacks(list: CustomAiPack[]): void {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") return;
  try {
    window.localStorage.setItem(CUSTOM_AI_PACKS_KEY, JSON.stringify(list.slice(0, MAX_CUSTOM_PACKS)));
  } catch {
    // Ignore storage quota errors.
  }
}

export function saveCustomAiPack(pack: CustomAiPack): CustomAiPack[] {
  const existing = loadCustomAiPacks().filter((p) => p.id !== pack.id);
  const next = [pack, ...existing].slice(0, MAX_CUSTOM_PACKS);
  persistCustomPacks(next);
  return next;
}

export function deleteCustomAiPack(id: string): CustomAiPack[] {
  const next = loadCustomAiPacks().filter((p) => p.id !== id);
  persistCustomPacks(next);
  return next;
}

export function exportCustomAiPacksJson(packs: CustomAiPack[] = loadCustomAiPacks()): string {
  return JSON.stringify(packs, null, 2);
}

export function importCustomAiPacksJson(raw: string): CustomAiPack[] {
  const parsed: unknown = JSON.parse(raw);
  const arr = Array.isArray(parsed) ? parsed : [parsed];
  const valid = arr.map(validateCustomAiPack).filter((p): p is CustomAiPack => p !== null);
  if (valid.length === 0) throw new Error("No valid custom AI packs found in JSON.");
  const merged = [...valid];
  for (const prev of loadCustomAiPacks()) {
    if (!merged.some((p) => p.id === prev.id || p.title === prev.title)) merged.push(prev);
  }
  const capped = merged.slice(0, MAX_CUSTOM_PACKS);
  persistCustomPacks(capped);
  return capped;
}

/** Wraps a CustomAiPack into a TaskPack runtime object consumable by `runTaskPack`. */
export function toRuntimeTaskPack(custom: CustomAiPack): TaskPack {
  return {
    id: custom.id as TaskPack["id"],
    titleKey: custom.title,
    descriptionKey: custom.description,
    prompt: custom.prompt,
    fields: custom.fields,
  };
}
