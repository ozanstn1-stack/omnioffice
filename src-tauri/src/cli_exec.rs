//! Execution engine for [`crate::cli::CliCommand`].

use crate::cli::CliCommand;
use pdfcore::docutil::OverwritePolicy;
use pdfcore::progress::CancelToken;

/// Runs a parsed CLI command and returns a short success message (or JSON when requested).
pub fn execute(command: &CliCommand) -> Result<String, String> {
    let silent = |_| ();
    let cancel = CancelToken::new();
    let policy = OverwritePolicy::Replace;
    match command {
        CliCommand::Merge { inputs, output } => {
            let (path, pages) =
                pdfcore::merge::merge_files(inputs, output, &Default::default(), policy, &silent, &cancel)
                    .map_err(|error| error.to_string())?;
            Ok(format!("merged {pages} page(s) into {}", path.display()))
        }
        CliCommand::Compress { input, output } => {
            pdfcore::compress::compress_pdf(input, output, &Default::default(), policy, None, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!("compressed into {}", output.display()))
        }
        CliCommand::Ocr { input, output, languages } => {
            let options = pdfcore::ocr::OcrOptions { languages: languages.clone(), ..Default::default() };
            let result = pdfcore::ocr::ocr_pdf(input, output, &options, policy, None, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!("OCR'd {} page(s) into {}", result.pages_processed, output.display()))
        }
        CliCommand::Convert { input, output } => {
            let info = crate::office::convert(input, output, &crate::office::ConvertOptions::default())
                .map_err(|error| error.message)?;
            Ok(format!("converted {} -> {}", info.input, info.output))
        }
        CliCommand::Split { input, output_dir, mode } => {
            let parts = pdfcore::organize::split_pdf(input, mode, output_dir, policy, None, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!("split into {} part(s) in {}", parts.len(), output_dir.display()))
        }
        CliCommand::Pdfa { input, output, level } => {
            let parsed = pdfcore::pdfa::PdfaLevel::parse(level).map_err(|error| error.to_string())?;
            let report = pdfcore::pdfa::convert_pdfa(input, output, parsed, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "converted to PDF/A-{} into {} (valid={}, failures={}, warnings={})",
                parsed.as_str(),
                output.display(),
                report.valid,
                report.failures,
                report.warnings
            ))
        }
        CliCommand::Verify { input, json } => {
            let bytes = std::fs::read(input).map_err(|error| error.to_string())?;
            let roots = crate::trust_store::load_combined_roots(None);
            let report = if crate::udf_sign::is_udf_path_or_zip(input, &bytes) {
                crate::udf_sign::verify_udf_bytes(&bytes, &roots)
            } else {
                pdfcore::trust::verify_signatures_with_trust(&bytes, &roots)
            };
            let invalid = report
                .signatures
                .iter()
                .any(|sig| !sig.signature_valid || !sig.digest_matches || sig.modified_after_signing);
            let rendered = if *json {
                serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
            } else if report.signatures.is_empty() {
                if report.warnings.is_empty() {
                    format!("{}: unsigned (0 signatures)", input.display())
                } else {
                    format!("{}: unsigned ({})", input.display(), report.warnings.join("; "))
                }
            } else {
                let mut lines = vec![format!("{}: {} signature(s)", input.display(), report.signatures.len())];
                for sig in &report.signatures {
                    let state = if !sig.signature_valid || !sig.digest_matches || sig.modified_after_signing {
                        "INVALID"
                    } else if sig.trust == "trusted" {
                        "VALID+TRUSTED"
                    } else {
                        "VALID (untrusted/unknown root)"
                    };
                    lines.push(format!("  - {} [{}]: {state}", sig.field_name, sig.sub_filter));
                }
                lines.join("\n")
            };
            if invalid {
                Err(rendered)
            } else {
                Ok(rendered)
            }
        }
        CliCommand::Sanitize { input, output } => {
            let report = pdfcore::sanitize::sanitize_pdf(
                input,
                output,
                &pdfcore::sanitize::SanitizeOptions::default(),
                &silent,
                &cancel,
            )
            .map_err(|error| error.to_string())?;
            let total_removed = report.javascript_removed
                + report.embedded_files_removed
                + report.actions_removed
                + report.metadata_removed
                + report.annotations_removed
                + report.links_removed;
            Ok(format!("sanitized into {} ({total_removed} item(s) removed)", output.display()))
        }
        CliCommand::Watermark { input, output, text, opacity } => {
            let options =
                pdfcore::watermark::WatermarkOptions { text: text.clone(), opacity: *opacity, ..Default::default() };
            pdfcore::watermark::add_watermark(input, output, &options, policy, None, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!("watermarked into {}", output.display()))
        }
        CliCommand::Recipe { input, output, recipe_path } => {
            let raw = std::fs::read(recipe_path).map_err(|error| format!("read recipe: {error}"))?;
            let recipe: crate::recipes::Recipe =
                serde_json::from_slice(&raw).map_err(|error| format!("parse recipe JSON: {error}"))?;
            let applied = crate::recipes::run_recipe(input, output, &recipe, None, &silent, &cancel)
                .map_err(|error| error.to_string())?;
            Ok(format!("applied recipe '{}' ({}) into {}", recipe.name, applied.join(" -> "), output.display()))
        }
        CliCommand::Info { input, json } => {
            let info = pdfcore::info::pdf_info(input, None).map_err(|error| error.to_string())?;
            if *json {
                serde_json::to_string_pretty(&info).map_err(|error| error.to_string())
            } else {
                Ok(format!(
                    "{}: {} page(s), PDF {}, {} bytes, encrypted={}, textLayer={}, outline={}, title={:?}, author={:?}",
                    info.file_name,
                    info.page_count,
                    info.pdf_version,
                    info.file_size_bytes,
                    info.encrypted,
                    info.has_text_layer,
                    info.outline.len(),
                    info.title,
                    info.author
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse;
    use lopdf::dictionary;
    use pdfcore::pages::SplitMode;
    use std::path::{Path, PathBuf};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn make_pdf(path: &Path, pages: usize) {
        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..pages {
            let content = doc.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), b"BT ET".to_vec()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()], "Contents" => content,
            });
            kids.push(page.into());
        }
        let pages_dict = dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => pages as i64 };
        doc.objects.insert(pages_id, lopdf::Object::Dictionary(pages_dict));
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    #[test]
    fn parses_v10_cli_subcommands_and_flags() {
        assert_eq!(
            parse(&args(&["app", "--cli", "convert", "a.docx", "-o", "a.pdf"])).unwrap(),
            Some(CliCommand::Convert { input: PathBuf::from("a.docx"), output: PathBuf::from("a.pdf") })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "split", "a.pdf", "-o", "out", "--max-mb", "5"])).unwrap(),
            Some(CliCommand::Split {
                input: PathBuf::from("a.pdf"),
                output_dir: PathBuf::from("out"),
                mode: SplitMode::MaxSizeBytes { max_bytes: 5 * 1024 * 1024 },
            })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "split", "a.pdf", "-o", "out", "--bookmarks", "--level", "2"])).unwrap(),
            Some(CliCommand::Split {
                input: PathBuf::from("a.pdf"),
                output_dir: PathBuf::from("out"),
                mode: SplitMode::ByBookmarks { max_level: Some(2) },
            })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "split", "a.pdf", "-o", "out", "--ranges", "1-2, 4"])).unwrap(),
            Some(CliCommand::Split {
                input: PathBuf::from("a.pdf"),
                output_dir: PathBuf::from("out"),
                mode: SplitMode::Ranges { ranges: vec!["1-2".into(), "4".into()] },
            })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "pdfa", "a.pdf", "-o", "b.pdf", "--level", "3b"])).unwrap(),
            Some(CliCommand::Pdfa {
                input: PathBuf::from("a.pdf"),
                output: PathBuf::from("b.pdf"),
                level: "3b".into(),
            })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "verify", "doc.udf", "--json"])).unwrap(),
            Some(CliCommand::Verify { input: PathBuf::from("doc.udf"), json: true })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "info", "doc.pdf", "--json"])).unwrap(),
            Some(CliCommand::Info { input: PathBuf::from("doc.pdf"), json: true })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "sanitize", "a.pdf", "-o", "s.pdf"])).unwrap(),
            Some(CliCommand::Sanitize { input: PathBuf::from("a.pdf"), output: PathBuf::from("s.pdf") })
        );
        assert_eq!(
            parse(&args(&[
                "app",
                "--cli",
                "watermark",
                "a.pdf",
                "-o",
                "w.pdf",
                "--text",
                "TASLAK",
                "--opacity",
                "0.4"
            ]))
            .unwrap(),
            Some(CliCommand::Watermark {
                input: PathBuf::from("a.pdf"),
                output: PathBuf::from("w.pdf"),
                text: "TASLAK".into(),
                opacity: 0.4,
            })
        );
        assert_eq!(
            parse(&args(&["app", "--cli", "recipe", "a.docx", "-o", "r.pdf", "--recipe", "uyap.json"])).unwrap(),
            Some(CliCommand::Recipe {
                input: PathBuf::from("a.docx"),
                output: PathBuf::from("r.pdf"),
                recipe_path: PathBuf::from("uyap.json"),
            })
        );
        assert!(parse(&args(&["app", "--cli", "split", "a.pdf", "-o", "out", "--every", "2", "--bookmarks"])).is_err());
        assert!(parse(&args(&["app", "--cli", "watermark", "a.pdf", "-o", "w.pdf"])).is_err());
        assert!(parse(&args(&["app", "--cli", "watermark", "a.pdf", "-o", "w.pdf", "--text", "X", "--opacity", "2"]))
            .is_err());
    }

    #[test]
    fn executes_convert_split_sanitize_watermark_info_verify_and_recipe_cli() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("hello.txt");
        std::fs::write(&txt, "Merhaba CLI 2.0").unwrap();
        let converted = dir.path().join("hello.pdf");
        let msg = execute(&CliCommand::Convert { input: txt.clone(), output: converted.clone() }).unwrap();
        assert!(msg.contains("converted"), "{msg}");
        assert!(std::fs::read(&converted).unwrap().starts_with(b"%PDF-"));

        let multi = dir.path().join("multi.pdf");
        make_pdf(&multi, 3);
        let split_dir = dir.path().join("parts");
        let msg = execute(&CliCommand::Split {
            input: multi.clone(),
            output_dir: split_dir.clone(),
            mode: SplitMode::EveryN { n: 2 },
        })
        .unwrap();
        assert!(msg.contains("split into 2 part"), "{msg}");

        let sanitized = dir.path().join("sanitized.pdf");
        let msg = execute(&CliCommand::Sanitize { input: multi.clone(), output: sanitized.clone() }).unwrap();
        assert!(msg.contains("sanitized"), "{msg}");
        assert!(std::fs::read(&sanitized).unwrap().starts_with(b"%PDF-"));

        let watermarked = dir.path().join("wm.pdf");
        let msg = execute(&CliCommand::Watermark {
            input: multi.clone(),
            output: watermarked.clone(),
            text: "GIZLI".into(),
            opacity: 0.3,
        })
        .unwrap();
        assert!(msg.contains("watermarked"), "{msg}");
        assert!(std::fs::read(&watermarked).unwrap().starts_with(b"%PDF-"));

        let info_json = execute(&CliCommand::Info { input: multi.clone(), json: true }).unwrap();
        let parsed_info: serde_json::Value = serde_json::from_str(&info_json).unwrap();
        assert_eq!(parsed_info["pageCount"], 3);

        let verify_json = execute(&CliCommand::Verify { input: multi.clone(), json: true }).unwrap();
        let parsed_verify: serde_json::Value = serde_json::from_str(&verify_json).unwrap();
        assert_eq!(parsed_verify["signatures"], serde_json::json!([]));

        let recipe_path = dir.path().join("recipe.json");
        std::fs::write(
            &recipe_path,
            serde_json::json!({
                "id": "cli-test",
                "name": "CLI Sanitize",
                "steps": [{ "kind": "convertToPdf" }, { "kind": "sanitize", "options": {} }]
            })
            .to_string(),
        )
        .unwrap();
        let recipe_out = dir.path().join("recipe_out.pdf");
        let msg = execute(&CliCommand::Recipe { input: txt, output: recipe_out.clone(), recipe_path }).unwrap();
        assert!(msg.contains("applied recipe"), "{msg}");
        assert!(std::fs::read(&recipe_out).unwrap().starts_with(b"%PDF-"));
    }
}
