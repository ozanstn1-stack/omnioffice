/** Pure RFC 5545 .ics export/import and recurrence helpers for Planner 2.0. */

export type TaskRecurrence = "none" | "daily" | "weekly" | "monthly";

export interface PlannerIcsItem {
  uid: string;
  title: string;
  dueDate: string; // YYYY-MM-DD
  done?: boolean;
  notes?: string;
}

function escapeIcsText(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/;/g, "\\;").replace(/,/g, "\\,").replace(/\r?\n/g, "\\n");
}

function unescapeIcsText(value: string): string {
  return value.replace(/\\n/gi, "\n").replace(/\\,/g, ",").replace(/\\;/g, ";").replace(/\\\\/g, "\\");
}

function compactDate(iso: string): string {
  return iso.replace(/-/g, "").slice(0, 8);
}

function expandDate(compact: string): string | null {
  const clean = compact.trim().slice(0, 8);
  if (!/^\d{8}$/.test(clean)) return null;
  return `${clean.slice(0, 4)}-${clean.slice(4, 6)}-${clean.slice(6, 8)}`;
}

export function exportTasksToIcs(items: PlannerIcsItem[]): string {
  const lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//OmniOffice//Planner 2.0//TR", "CALSCALE:GREGORIAN"];
  for (const item of items) {
    if (!item.dueDate) continue;
    lines.push("BEGIN:VTODO");
    lines.push(`UID:${escapeIcsText(item.uid)}@omnioffice.local`);
    lines.push(`SUMMARY:${escapeIcsText(item.title)}`);
    lines.push(`DUE;VALUE=DATE:${compactDate(item.dueDate)}`);
    lines.push(`STATUS:${item.done ? "COMPLETED" : "NEEDS-ACTION"}`);
    if (item.notes) lines.push(`DESCRIPTION:${escapeIcsText(item.notes)}`);
    lines.push("END:VTODO");
  }
  lines.push("END:VCALENDAR");
  return lines.join("\r\n") + "\r\n";
}

export function parseIcsTasks(icsText: string): PlannerIcsItem[] {
  const unfolded = icsText.replace(/\r?\n[ \t]/g, "");
  const lines = unfolded.split(/\r?\n/);
  const out: PlannerIcsItem[] = [];
  let active: Partial<PlannerIcsItem> | null = null;
  for (const line of lines) {
    if (line === "BEGIN:VTODO" || line === "BEGIN:VEVENT") {
      active = {};
      continue;
    }
    if ((line === "END:VTODO" || line === "END:VEVENT") && active) {
      if (active.title && active.dueDate) {
        out.push({
          uid: active.uid || `ics-${out.length + 1}`,
          title: active.title,
          dueDate: active.dueDate,
          done: Boolean(active.done),
          notes: active.notes,
        });
      }
      active = null;
      continue;
    }
    if (!active) continue;
    const colon = line.indexOf(":");
    if (colon === -1) continue;
    const key = line.slice(0, colon).split(";")[0]!.toUpperCase();
    const val = line.slice(colon + 1);
    if (key === "UID") active.uid = unescapeIcsText(val);
    else if (key === "SUMMARY") active.title = unescapeIcsText(val);
    else if (key === "DUE" || key === "DTSTART") {
      const parsed = expandDate(val);
      if (parsed) active.dueDate = parsed;
    } else if (key === "STATUS") active.done = val.trim().toUpperCase() === "COMPLETED";
    else if (key === "DESCRIPTION") active.notes = unescapeIcsText(val);
  }
  return out;
}

export function nextRecurrenceDate(isoDate: string, recurrence: TaskRecurrence): string | null {
  if (recurrence === "none") return null;
  const parts = isoDate.split("-").map(Number);
  if (parts.length !== 3 || parts.some((n) => !Number.isFinite(n))) return null;
  const dt = new Date(Date.UTC(parts[0]!, parts[1]! - 1, parts[2]!));
  if (recurrence === "daily") dt.setUTCDate(dt.getUTCDate() + 1);
  else if (recurrence === "weekly") dt.setUTCDate(dt.getUTCDate() + 7);
  else if (recurrence === "monthly") dt.setUTCMonth(dt.getUTCMonth() + 1);
  const y = dt.getUTCFullYear();
  const m = String(dt.getUTCMonth() + 1).padStart(2, "0");
  const d = String(dt.getUTCDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}
