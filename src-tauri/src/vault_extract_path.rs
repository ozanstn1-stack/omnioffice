use super::extract::*;
use super::*;

pub(super) fn pdf_extract(path: &Path, ocr_enabled: bool, warnings: &mut WarningSink) -> ExtractedDocument {
    let mut extracted = metadata_only(path);
    if !pdfcore::render::is_available() {
        warnings.push(format!(
            "{}: the PDF engine is not available; the file is indexed without a text layer.",
            path.display()
        ));
        return extracted;
    }
    let pdfium = match pdfcore::render::pdfium_instance() {
        Ok(pdfium) => pdfium,
        Err(error) => {
            warnings.push(format!("{}: the PDF engine could not be loaded ({error}).", path.display()));
            return extracted;
        }
    };
    let document = match pdfium.load_pdf_from_file(path, None) {
        Ok(document) => document,
        Err(error) => {
            warnings.push(format!("{}: the PDF could not be opened ({error}).", path.display()));
            return extracted;
        }
    };
    let mut text = String::new();
    let mut text_chars = 0usize;
    let mut truncated = false;
    for (index, page) in document.pages().iter().enumerate() {
        let page_text = match page.text() {
            Ok(page_text) => page_text.all(),
            Err(error) => {
                warnings.push(format!("{}: page {} could not be read ({error}).", path.display(), index + 1));
                String::new()
            }
        };
        if page_text.trim().is_empty() {
            continue;
        }
        push_location(&mut extracted.locations, format!("page {}", index + 1), &page_text, path, warnings);
        if truncated {
            continue;
        }
        let page_chars = page_text.chars().count();
        if text_chars + page_chars > MAX_EXTRACTED_CHARS {
            let (head, _) = truncate_chars(&page_text, MAX_EXTRACTED_CHARS.saturating_sub(text_chars));
            text.push_str(&head);
            truncated = true;
            warnings.push(format!("{}: extracted text was truncated after page {}.", path.display(), index + 1));
        } else {
            text.push_str(&page_text);
            text.push('\n');
            text_chars += page_chars + 1;
        }
    }
    if text.trim().is_empty() && ocr_enabled {
        let mut ocr_warnings = Vec::new();
        for (page, page_text) in crate::vault_ocr::extract_scanned_pdf(path, true, &mut ocr_warnings) {
            push_location(&mut extracted.locations, format!("page {page}"), &page_text, path, warnings);
            text.push_str(&page_text);
            text.push('\n');
        }
        for warning in ocr_warnings {
            warnings.push(warning);
        }
    }
    extracted.text = text;
    extracted
}

pub(super) fn extract_path(
    path: &Path,
    extension: &str,
    ocr_enabled: bool,
    warnings: &mut WarningSink,
) -> ExtractedDocument {
    match extension {
        "docx" | "docm" | "dotx" => match docx::read_docx_file(path) {
            Ok(read) => writer_extract(&read.document, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the document could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "odt" => match odf::read_odt_file(path) {
            Ok(read) => writer_extract(&read.document, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the document could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "rtf" => match rtf::read_rtf_file(path) {
            Ok(read) => writer_extract(&read.document, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the document could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "txt" | "md" | "markdown" | "html" | "htm" => {
            let bytes = match officecore::io::read_bytes(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    warnings.push(format!("{}: the file could not be read ({}).", path.display(), error.message));
                    return metadata_only(path);
                }
            };
            let decoded = match officecore::zip::decode_utf8(&bytes, "text") {
                Ok(decoded) => decoded,
                Err(error) => {
                    warnings.push(format!("{}: the file could not be decoded ({}).", path.display(), error.message));
                    return metadata_only(path);
                }
            };
            let text = if extension == "html" || extension == "htm" { strip_html_tags(&decoded) } else { decoded };
            let title = officecore::io::file_stem(path);
            let document = textio::text_to_document(&text, &title);
            writer_extract(&document, &[], path, warnings)
        }
        "xlsx" | "xlsm" | "xls" => match xlsx::read_workbook_file(path) {
            Ok(read) => workbook_extract(&read.workbook, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the spreadsheet could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "ods" => match odf::read_ods_file(path) {
            Ok(read) => workbook_extract(&read.workbook, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the spreadsheet could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "csv" | "tsv" => {
            let bytes = match officecore::io::read_bytes(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    warnings.push(format!("{}: the file could not be read ({}).", path.display(), error.message));
                    return metadata_only(path);
                }
            };
            let mut options = csvio::CsvOptions::default();
            if extension == "tsv" {
                options.delimiter = "tab".into();
            }
            match csvio::parse_csv(&bytes, &options) {
                Ok(read) => {
                    let mut workbook = read.workbook;
                    workbook.title = officecore::io::file_stem(path);
                    workbook_extract(&workbook, &read.warnings, path, warnings)
                }
                Err(error) => {
                    warnings.push(format!("{}: the file could not be parsed ({}).", path.display(), error.message));
                    metadata_only(path)
                }
            }
        }
        "pptx" | "pptm" => match pptx::read_pptx_file(path) {
            Ok(read) => deck_extract(&read.deck, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the presentation could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "odp" => match odf::read_odp_file(path) {
            Ok(read) => deck_extract(&read.deck, &read.warnings, path, warnings),
            Err(error) => {
                warnings.push(format!("{}: the presentation could not be read ({}).", path.display(), error.message));
                metadata_only(path)
            }
        },
        "pdf" => pdf_extract(path, ocr_enabled, warnings),
        _ => metadata_only(path),
    }
}
