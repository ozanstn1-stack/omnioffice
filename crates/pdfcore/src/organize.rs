//! Page organization: apply a page plan (order, deletion, duplication,
//! rotation), extract pages, delete pages, rotate pages and split documents.

use crate::docutil::*;
use crate::error::{PdfError, PdfResult};
use crate::pages::{format_groups, groups_to_pages, plan_split, SplitMode};
use crate::progress::{CancelToken, ProgressCallback, ProgressEvent};
use std::path::{Path, PathBuf};

/// Applies a full page plan to a document. `plan` entries reference 1-based
/// source page numbers of the *input* file, in the desired output order.
pub fn apply_page_plan(
    input: &Path,
    plan: &[PagePlanItem],
    output: &Path,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    if plan.is_empty() {
        return Err(PdfError::InvalidInput("the plan contains no pages".into()));
    }
    let mut doc = load_document(input, password)?;
    let total = doc.get_pages().len() as u32;
    if total == 0 {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }
    for item in plan {
        if item.blank {
            continue;
        }
        if item.source_page == 0 || item.source_page > total {
            return Err(PdfError::RangeOutOfBounds);
        }
    }
    materialize_all_pages(&mut doc)?;
    let before: std::collections::HashSet<lopdf::ObjectId> = doc.get_pages().values().copied().collect();
    rebuild_page_tree(&mut doc, plan)?;
    // Pages the plan dropped are gone from the tree, but everything that named them
    // is not: links, outline entries, the catalog's `/OpenAction`, the name tree,
    // structure elements, form fields and article threads. Each of those would keep
    // the page object - and the content on it - alive in the written file.
    let remaining: std::collections::HashSet<lopdf::ObjectId> = doc.get_pages().values().copied().collect();
    let removed: std::collections::HashSet<lopdf::ObjectId> = before.difference(&remaining).copied().collect();
    crate::dest_prune::prune_references_to(&mut doc, &removed);
    crate::prune_struct::prune_structure(&mut doc, &removed);
    crate::prune_forms_threads::prune_forms(&mut doc, &removed);
    crate::prune_forms_threads::prune_threads(&mut doc, &removed);
    // Actions can carry a chain of steps, and `/PageLabels` counts positions: both
    // still describe the document the plan started from.
    crate::prune_actions::prune_actions(&mut doc, &removed);
    crate::page_labels::remap_page_labels(&mut doc, plan);
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut doc, &final_path, true)?;
    Ok(final_path)
}

pub fn extract_pages(
    input: &Path,
    pages: &[u32],
    output: &Path,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    let plan: Vec<PagePlanItem> =
        pages.iter().map(|p| PagePlanItem { source_page: *p, ..Default::default() }).collect();
    apply_page_plan(input, &plan, output, policy, password)
}

pub fn delete_pages(
    input: &Path,
    pages: &[u32],
    output: &Path,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    let doc = load_document(input, password)?;
    let total = doc.get_pages().len() as u32;
    if total == 0 {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }
    let delete: std::collections::HashSet<u32> = pages.iter().copied().collect();
    if delete.len() as u32 >= total {
        return Err(PdfError::InvalidInput("cannot delete every page of the document".into()));
    }
    let plan: Vec<PagePlanItem> = (1..=total)
        .filter(|p| !delete.contains(p))
        .map(|p| PagePlanItem { source_page: p, ..Default::default() })
        .collect();
    // The plan is the deletion, and `apply_page_plan` cleans up everything that
    // pointed at the pages it leaves out.
    apply_page_plan(input, &plan, output, policy, password)
}

pub fn rotate_pages(
    input: &Path,
    pages: &[u32],
    degrees: i32,
    output: &Path,
    policy: OverwritePolicy,
    password: Option<&str>,
) -> PdfResult<PathBuf> {
    if !matches!(degrees, 90 | 180 | 270 | -90 | -180 | -270) {
        return Err(PdfError::InvalidInput("rotation must be 90, 180 or 270 degrees".into()));
    }
    let mut doc = load_document(input, password)?;
    let total = doc.get_pages().len() as u32;
    let target: std::collections::HashSet<u32> =
        if pages.is_empty() { (1..=total).collect() } else { pages.iter().copied().collect() };
    for p in &target {
        if *p == 0 || *p > total {
            return Err(PdfError::RangeOutOfBounds);
        }
    }
    let plan: Vec<PagePlanItem> = (1..=total)
        .map(|p| PagePlanItem {
            source_page: p,
            rotation_delta: if target.contains(&p) { degrees } else { 0 },
            ..Default::default()
        })
        .collect();
    materialize_all_pages(&mut doc)?;
    rebuild_page_tree(&mut doc, &plan)?;
    let final_path = resolve_output_path(output, policy)?;
    save_document(&mut doc, &final_path, true)?;
    Ok(final_path)
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, serde::Serialize)]
pub struct SplitPart {
    pub path: String,
    pub first_page: u32,
    pub last_page: u32,
}

/// Turns a PDF bookmark title into a safe, concise filename segment.
pub fn sanitize_bookmark_slug(title: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
        if out.chars().count() >= 40 {
            break;
        }
    }
    out.trim_matches('_').to_string()
}

fn build_part_bytes(base: &lopdf::Document, start: u32, end: u32) -> PdfResult<Vec<u8>> {
    let mut working = base.clone();
    let plan: Vec<PagePlanItem> =
        (start..=end).map(|p| PagePlanItem { source_page: p, ..Default::default() }).collect();
    rebuild_page_tree(&mut working, &plan)?;
    working.compress();
    crate::annotate::prune_orphan_annotations(&mut working);
    working.prune_objects();
    working.renumber_objects();
    let mut buf = Vec::new();
    working.save_to(&mut buf).map_err(PdfError::from_io)?;
    Ok(buf)
}

fn plan_split_by_bookmarks(
    doc: &lopdf::Document,
    total_pages: u32,
    max_level: u32,
) -> PdfResult<Vec<(u32, u32, Option<String>)>> {
    let catalog = doc.catalog().map_err(|_| PdfError::InvalidPdf("missing catalog".into()))?;
    let outline = crate::inspect::read_outline(doc, catalog)?;
    let cap = max_level.max(1);
    let mut starts: Vec<(u32, String)> = outline
        .into_iter()
        .filter(|entry| entry.depth < cap && entry.page >= 1 && entry.page <= total_pages)
        .map(|entry| (entry.page, entry.title))
        .collect();
    if starts.is_empty() {
        return Err(PdfError::InvalidInput("document has no bookmarks to split by".into()));
    }
    starts.sort_by_key(|(page, _)| *page);
    let mut deduped: Vec<(u32, Option<String>)> = Vec::new();
    for (page, title) in starts {
        if deduped.last().is_some_and(|(p, _)| *p == page) {
            continue;
        }
        let slug = sanitize_bookmark_slug(&title);
        deduped.push((page, if slug.is_empty() { None } else { Some(slug) }));
    }
    if deduped.first().is_some_and(|(p, _)| *p > 1) {
        deduped.insert(0, (1, None));
    }
    let mut groups = Vec::with_capacity(deduped.len());
    for i in 0..deduped.len() {
        let (start, slug) = &deduped[i];
        let end = deduped.get(i + 1).map(|(next, _)| next.saturating_sub(1)).unwrap_or(total_pages);
        if *start <= end {
            groups.push((*start, end, slug.clone()));
        }
    }
    Ok(groups)
}

fn split_by_max_size(
    base: &lopdf::Document,
    total: u32,
    max_bytes: u64,
    stem: &str,
    output_dir: &Path,
    policy: OverwritePolicy,
    progress: &ProgressCallback,
    cancel: &CancelToken,
) -> PdfResult<Vec<SplitPart>> {
    if max_bytes < 64 * 1024 {
        return Err(PdfError::InvalidInput("target maximum size must be at least 64 KB".into()));
    }
    let mut parts = Vec::new();
    let mut start = 1u32;
    while start <= total {
        cancel.check()?;
        progress(ProgressEvent::new("split.part", start as u64, total as u64));
        let single = build_part_bytes(base, start, start)?;
        let (chosen_end, chosen_bytes) = if start == total || single.len() as u64 > max_bytes {
            (start, single)
        } else {
            let mut low = start;
            let mut high = total;
            let mut best_end = start;
            let mut best_bytes = single;
            let mut probe = (start + 1).min(total);
            while probe <= total {
                cancel.check()?;
                let candidate = build_part_bytes(base, start, probe)?;
                if candidate.len() as u64 <= max_bytes {
                    best_end = probe;
                    best_bytes = candidate;
                    low = probe;
                    if probe == total {
                        high = total;
                        break;
                    }
                    let step = (probe - start).max(1);
                    probe = probe.saturating_add(step).min(total);
                } else {
                    high = probe.saturating_sub(1);
                    break;
                }
            }
            while low < high {
                cancel.check()?;
                let mid = low + (high - low).div_ceil(2);
                let candidate = build_part_bytes(base, start, mid)?;
                if candidate.len() as u64 <= max_bytes {
                    best_end = mid;
                    best_bytes = candidate;
                    low = mid;
                } else {
                    high = mid.saturating_sub(1);
                }
            }
            (best_end, best_bytes)
        };
        let name = format!("{stem}_{start:04}-{chosen_end:04}.pdf");
        let target = resolve_output_path(&output_dir.join(name), policy)?;
        crate::docutil::write_bytes_atomic(&target, &chosen_bytes)?;
        parts.push(SplitPart { path: target.display().to_string(), first_page: start, last_page: chosen_end });
        start = chosen_end + 1;
    }
    Ok(parts)
}

/// Splits a document into several files. `output_dir` is created if missing.
/// File names follow `<stem>_<range>.pdf` (or `<stem>_<idx>_<bookmark>.pdf`).
pub fn split_pdf(
    input: &Path,
    mode: &SplitMode,
    output_dir: &Path,
    policy: OverwritePolicy,
    password: Option<&str>,
    progress: &ProgressCallback,
    cancel: &CancelToken,
) -> PdfResult<Vec<SplitPart>> {
    let mut doc = load_document(input, password)?;
    let total = doc.get_pages().len() as u32;
    if total == 0 {
        return Err(PdfError::InvalidPdf("document has no pages".into()));
    }
    if !output_dir.exists() {
        std::fs::create_dir_all(output_dir).map_err(PdfError::from_io)?;
    }
    let stem = input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "document".to_string());
    if let SplitMode::MaxSizeBytes { max_bytes } = mode {
        materialize_all_pages(&mut doc)?;
        return split_by_max_size(&doc, total, *max_bytes, &stem, output_dir, policy, progress, cancel);
    }
    let groups: Vec<(u32, u32, Option<String>)> = match mode {
        SplitMode::ByBookmarks { max_level } => plan_split_by_bookmarks(&doc, total, max_level.unwrap_or(1))?,
        _ => plan_split(mode, total)?.into_iter().map(|(a, b)| (a, b, None)).collect(),
    };
    materialize_all_pages(&mut doc)?;
    let mut parts = Vec::new();
    for (index, (a, b, slug)) in groups.iter().enumerate() {
        cancel.check()?;
        progress(ProgressEvent::new("split.part", (index + 1) as u64, groups.len() as u64));
        let mut working = doc.clone();
        let plan: Vec<PagePlanItem> =
            (*a..=*b).map(|p| PagePlanItem { source_page: p, ..Default::default() }).collect();
        rebuild_page_tree(&mut working, &plan)?;
        let name = if let Some(s) = slug {
            format!("{stem}_{:02}_{s}.pdf", index + 1)
        } else if groups.len() == 1 || a == b && groups.len() > 50 {
            format!("{stem}_page_{a:04}.pdf")
        } else {
            format!("{stem}_{a:04}-{b:04}.pdf")
        };
        let target = resolve_output_path(&output_dir.join(name), policy)?;
        save_document(&mut working, &target, true)?;
        parts.push(SplitPart { path: target.display().to_string(), first_page: *a, last_page: *b });
    }
    Ok(parts)
}

/// Splits into individual pages (convenience used by the UI).
pub fn split_individual(
    input: &Path,
    output_dir: &Path,
    policy: OverwritePolicy,
    progress: &ProgressCallback,
    cancel: &CancelToken,
) -> PdfResult<Vec<SplitPart>> {
    split_pdf(input, &SplitMode::Individual, output_dir, policy, None, progress, cancel)
}

pub fn split_group_summary(groups: &[(u32, u32)]) -> String {
    format_groups(groups)
}

/// Expands groups to page numbers (re-export for command layer).
pub fn expand_groups(groups: &[(u32, u32)]) -> Vec<u32> {
    groups_to_pages(groups)
}
