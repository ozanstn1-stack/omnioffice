//! OmniOffice - Tauri application shell.
//!
//! The heavy lifting lives in `pdfcore`; this layer wires commands, events,
//! cancellation and engine discovery.

mod ai;
mod ai_vault;
#[cfg(target_os = "android")]
mod android_background;
mod android_intent;
#[cfg(target_os = "android")]
mod android_keystore;
mod android_lan;
mod android_print;
mod android_privacy;
mod android_share;
mod android_tts;
// Android in-app update; host tests cover the URL/checksum helpers too.
#[cfg(any(target_os = "android", test))]
mod android_update;
#[cfg(any(target_os = "android", test))]
mod background_work;
pub mod cli;
mod cli_exec;
#[cfg(test)]
mod command_acl;
mod commands;
mod compare_export;
mod concurrency;
mod crash_log;
mod diagnostics;
mod eml_export;
mod evidence;
mod file_dirs;
mod files;
mod invoice_hybrid;
mod ipc;
mod jobs;
mod lan_sync;
mod launch;
mod library;
mod links;
mod netpolicy;
mod oauth;
mod office;
pub(crate) mod office_convert;
pub(crate) mod office_extras;
mod office_pdfa;
pub(crate) mod office_storage;
mod office_tools;
mod paths;
mod paths_policy;
mod paths_read;
mod pdf_attachments;
mod pdf_form_batch;
mod pdf_form_builder;
mod pdf_tables;
mod pdf_v3;
mod person_cards;
mod plugin;
mod presenter_remote;
mod presenter_remote_html;
mod privacy_lock;
mod provenance;
mod qr_cmd;
mod recent;
mod recipes;
mod scanner;
mod secret;
mod sign;
mod sign_cng;
mod signatures;
mod sync;
mod trust_store;
mod udf_sign;
mod update;
mod vault;
mod vault_index;
mod vault_ocr;
mod verify_batch;
mod window_events;
#[cfg(test)]
mod wire_contract;
pub mod worker;

use jobs::{JobRegistry, JobStore};
use tauri::Manager;

/// Brings the main window to the front for a forwarded launch (it may be hidden).
#[cfg(desktop)]
fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Single instance: forwards second-launch args (launch.rs) and focuses the window.
#[cfg(desktop)]
fn single_instance_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_single_instance::init(|app, argv, cwd| {
        launch::forward(app, argv, &cwd);
        focus_main_window(app);
    })
}

/// Hands the log directory to the panic hook before the first window exists.
fn crash_log_dir_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry>::new("omnioffice-crash-log")
        .setup(|app, _api| {
            if let Ok(dir) = app.path().app_log_dir() {
                crash_log::set_log_dir(dir);
            }
            Ok(())
        })
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Panics unwind through this boundary; the hook writes crash.log before
    // the unwind reaches Tauri (the workspace keeps panic = "unwind").
    crash_log::install_panic_hook();
    // Persistent job history shared by the registry and the jobs_* commands.
    let job_store = JobStore::shared();
    let builder = tauri::Builder::default();
    // The single-instance plugin has to come first: a second launch must be
    // detected (and exit) before any other plugin or the setup hook runs.
    #[cfg(desktop)]
    let builder = builder.plugin(single_instance_plugin());
    let builder = builder
        .plugin(crash_log_dir_plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_android_fs::init())
        .manage(job_store.clone())
        .manage(JobRegistry::new(job_store))
        .manage(launch::LaunchQueue::default());
    // Android Keystore bridge for the secret store (API key, OAuth tokens,
    // WebDAV password); see android_keystore.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_keystore::init());
    // Foreground service that keeps the process alive while jobs run in the
    // background; see android_background.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_background::init());
    // Foreground service + multicast lock while a LAN folder is shared; see
    // android_lan.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_lan::init());
    // Android in-app update: downloads the release APK and opens the system
    // package installer; see android_update.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_update::init());
    // Android share sheet for app-private documents; see android_share.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_share::init());
    // Android privacy lock (FLAG_SECURE + BiometricPrompt); see android_privacy.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_privacy::init());
    // Android native print dialog (PrintManager); see android_print.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_print::init());
    // Android offline Text-to-Speech bridge (TextToSpeech); see android_tts.rs.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android_tts::init());
    // Desktop auto-update plus the `relaunch` used after installing one; both
    // are desktop only (Android updates run through android_update.rs).
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build()).plugin(tauri_plugin_process::init());

    builder
        .setup(|app| {
            // E1: app-owned directories are the only raw paths a release
            // webview may pass without a token (staging, cache, defaults).
            for directory in [
                app.path().app_cache_dir().ok(),
                app.path().app_data_dir().ok(),
                app.path().app_local_data_dir().ok(),
                app.path().app_config_dir().ok(),
                app.path().app_log_dir().ok(),
            ]
            .into_iter()
            .flatten()
            {
                crate::paths_policy::register_owned_root(directory);
            }
            crate::paths_policy::register_owned_root(std::env::temp_dir());
            // E1: a folder the human picked for output is a durable grant, so the
            // configured destinations keep working after a restart without a
            // live token.
            if let Ok(config_dir) = app.path().app_config_dir() {
                crate::paths_policy::load_grants(&config_dir);
            }

            // Android: keep a foreground service up for as long as any job runs,
            // so the system does not freeze the process when the app leaves the
            // screen.
            #[cfg(target_os = "android")]
            if let Some(registry) = app.try_state::<JobRegistry>() {
                registry.set_activity_listener(Box::new(android_background::set_active));
            }
            // Restore persisted job history from <config>/jobs.json and mark
            // previously running/queued jobs as `interrupted` after a restart or
            // Android activity recreation (while the foreground service keeps active
            // jobs alive).
            if let Ok(config_dir) = app.path().app_config_dir() {
                if let Some(store) = app.try_state::<std::sync::Arc<JobStore>>() {
                    store.attach_path(config_dir.join("jobs.json"));
                }
                // A scan cannot survive restart, so a persisted `scanning:
                // true` (crash / Android process death) is stale and must not
                // leave the vault UI permanently disabled.
                let _ = vault::repair_stored_status(&config_dir);
            }
            // Teach pdfcore where the bundled engines live. Both layouts are
            // covered: <install>/resources/engines (bundler default) and
            // <exe dir>/engines (portable layout).
            if let Ok(resource_dir) = app.path().resource_dir() {
                for candidate in [resource_dir.join("resources").join("engines"), resource_dir.join("engines")] {
                    if candidate.exists() {
                        pdfcore::engines::set_engine_base(candidate);
                        break;
                    }
                }
            }
            // Android: engines ship inside the APK. The native libraries live
            // in the app's lib directory (found by pdfcore) and the OCR models
            // are copied to the private files directory by the Android shell.
            #[cfg(target_os = "android")]
            {
                if let Ok(data_dir) = app.path().app_config_dir() {
                    pdfcore::engines::set_files_dir(data_dir.join("files"));
                }
                if let Ok(cache_dir) = app.path().app_cache_dir() {
                    let tmp = cache_dir.join("tmp");
                    let _ = std::fs::create_dir_all(&tmp);
                    // Android has no /tmp; tesseract and the temp-file helpers
                    // both honor TMPDIR, and child processes inherit it.
                    std::env::set_var("TMPDIR", &tmp);
                }
            }
            // Development/screenshot hook: keep the window above others so
            // automated captures are deterministic. No effect in normal use.
            #[cfg(desktop)]
            if std::env::var("PDFSAK_ALWAYS_ON_TOP").is_ok() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_always_on_top(true);
                }
            }
            // Fit the default window to the actual monitor so the layout is
            // never larger than the screen (laptops, high-DPI displays).
            #[cfg(desktop)]
            if let Some(window) = app.get_webview_window("main") {
                let monitor =
                    window.current_monitor().ok().flatten().or_else(|| window.primary_monitor().ok().flatten());
                if let Some(monitor) = monitor {
                    // Work in physical pixels: WebView2 applies the Windows
                    // DPI scale to the CSS viewport, so sizing in logical units
                    // can still overflow the screen on scaled displays.
                    let screen = monitor.size();
                    let target_width = (screen.width as f64 * 0.96).clamp(1100.0, 1780.0);
                    let target_height = (screen.height as f64 * 0.93).clamp(720.0, 1080.0);
                    let _ = window.set_size(tauri::PhysicalSize::new(target_width, target_height));
                    let _ = window.center();
                }
            }
            Ok(())
        })
        .on_window_event(window_events::handle)
        .invoke_handler(ipc::invoke_handler())
        .build(tauri::generate_context!())
        .expect("error while running OmniOffice")
        .run(window_events::on_run_event);
}

/// Writes the typed command bindings (tauri-specta, #316) to `path`. Every
/// command domain is listed here; the generated `specta.ts` is the single
/// source the frontend wrappers are built on.
#[cfg(feature = "bindings")]
pub fn export_typed_bindings(path: &std::path::Path) -> Result<(), String> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            vault::vault_status,
            vault::vault_configure,
            vault::vault_scan,
            vault::vault_import_files,
            vault::vault_search,
            vault::vault_search_hybrid,
            vault::vault_index_build,
            vault::vault_document_text,
            vault::vault_clear,
            sync::sync_get_config,
            sync::sync_save_config,
            sync::sync_test_connection,
            sync::sync_status,
            sync::sync_upload,
            sync::sync_download,
            sync::sync_list,
            sync::sync_resolve,
            sync::sync_forget,
            sync::sync_delete_remote,
            sync::sync_capabilities,
            lan_sync::lan_status,
            lan_sync::lan_rename,
            lan_sync::lan_host_start,
            lan_sync::lan_host_open_pairing,
            lan_sync::lan_host_stop,
            lan_sync::lan_host_unpair,
            lan_sync::lan_discover,
            lan_sync::lan_pair,
            lan_sync::lan_unpair,
            lan_sync::lan_plan,
            lan_sync::lan_apply,
            lan_sync::lan_sync_safe,
            lan_sync::lan_resolve_deletion,
            lan_sync::lan_trash_list,
            lan_sync::lan_trash_restore,
            lan_sync::lan_trash_purge,
            presenter_remote::presenter_remote_start,
            presenter_remote::presenter_remote_update_state,
            presenter_remote::presenter_remote_stop,
            presenter_remote::presenter_remote_status,
            oauth::oauth_status,
            oauth::oauth_save_client,
            oauth::oauth_connect,
            oauth::oauth_disconnect,
            plugin::plugin_list,
            plugin::plugin_read_source,
            plugin::plugin_install,
            plugin::plugin_install_from_dialog,
            plugin::plugin_install_sample,
            plugin::plugin_delete,
            plugin::plugin_file_read,
            plugin::plugin_file_write,
            plugin::plugin_pdf_read,
            plugin::plugin_http_request,
            ai::ai_get_settings,
            ai::ai_save_settings,
            ai::ai_clear_key,
            ai::ai_test_connection,
            ai::ai_document_preview,
            ai::ai_summarize,
            ai::ai_translate,
            ai::ai_ask,
            ai::ai_chat,
            ai::ai_chat_save,
            ai::ai_chat_list,
            ai::ai_chat_load,
            ai::ai_chat_delete,
            ai::ai_clear_data,
            ai::ai_extract_table,
            ai::ai_batch_run,
            ai::ai_cleanup_text,
            ai::ai_suggest_metadata,
            ai::ai_cancel,
            ai::edit::ai_edit_text,
            ai::ai_save_output,
            ai::ai_example_prompts,
            ai::ai_models,
            ai::ai_discover_models,
            ai_vault::ai_ask_vault,
            commands::ai_library_save,
            commands::ai_library_list,
            commands::ai_library_text,
            commands::ai_library_delete,
            commands::ai_library_clear,
            commands::ai_library_export,
            commands::ai_library_default_dir,
            office::office_startup_files,
            office::office_open_document,
            office::office_save_document,
            office::office_save_unit,
            office::office_export_pdf,
            office_pdfa::office_export_pdfa,
            office::office_convert,
            office::office_conversion_targets,
            office::office_open_invoice,
            office::office_open_invoice_package,
            office::office_invoice_summary,
            office::office_vat_rates,
            office::office_read_invoice_qr,
            invoice_hybrid::office_export_hybrid_invoice,
            invoice_hybrid::office_open_hybrid_invoice,
            office::office_open_eml,
            eml_export::office_export_eml_pdf,
            scanner::office_scan_pages,
            scanner::office_scan_preview,
            scanner::office_scan_detect,
            scanner::office_scan_detect_batch,
            office::office_mail_merge,
            office::office_mail_merge_preview,
            office::turkish_spellcheck,
            office::turkish_suggestions,
            office::office_clean,
            office::office_image_footprint,
            office::store_load,
            office::store_save,
            office::store_clear,
            office::history_push,
            office::history_list,
            office::history_load,
            office::history_clear,
            office::recovery_save,
            office::recovery_save_blobs,
            office::recovery_gc_blobs,
            office::recovery_list,
            office::recovery_load,
            office::recovery_discard,
            office::recovery_discard_all,
            office_tools::office_images_to_pdf,
            office_tools::office_pdf_to_images,
            office_tools::office_pdf_to_text,
            office_tools::office_pdf_add_form,
            office_tools::office_pdf_list_form,
            office::office_capabilities,
            office::office_model_capabilities,
            office::office_supported_extensions,
            office::office_compatibility,
            commands::app_info,
            update::update_check,
            update::update_open,
            links::open_external_link,
            diagnostics::diagnostics_report,
            commands::engine_status,
            commands::ocr_languages,
            files::file_token_pick,
            files::file_token_save,
            files::file_token_release,
            files::file_names,
            file_dirs::file_token_pick_directory,
            commands::cancel_job,
            jobs::jobs_list,
            jobs::jobs_clear_finished,
            jobs::jobs_register,
            jobs::jobs_progress,
            jobs::jobs_finish,
            jobs::jobs_retry,
            commands::load_settings,
            commands::save_settings,
            recent::load_recent,
            recent::add_recent,
            recent::update_recent_page,
            recent::clear_recent,
            commands::output_exists,
            commands::ensure_dir,
            commands::suggest_output,
            commands::file_sizes,
            commands::file_fingerprint,
            commands::open_document_file,
            commands::reveal_document_file,
            commands::dev_launch_context,
            android_intent::android_take_pending_open,
            android_intent::android_open_with_diagnostics,
            android_share::share_document_file,
            android_print::print_pdf_file,
            android_tts::tts_speak,
            android_tts::tts_stop,
            android_tts::tts_voices,
            commands::log_operation,
            commands::load_operations,
            commands::clear_operations,
            commands::log_frontend,
            launch::office_take_launch_files,
            launch::office_take_launch_skipped,
            commands::pdf_info,
            commands::page_thumbnail,
            commands::page_preview,
            commands::page_tile,
            commands::page_text,
            commands::search_document,
            commands::check_password,
            commands::merge_pdfs,
            commands::extract_pages,
            commands::delete_pages,
            commands::rotate_pages,
            commands::apply_page_plan,
            commands::split_pdf,
            commands::estimate_compression,
            commands::compress_pdf,
            commands::ocr_pdf,
            commands::protect_pdf,
            commands::unlock_pdf,
            commands::pdf_to_images,
            commands::images_to_pdf,
            commands::resize_pages,
            commands::crop_pages,
            commands::edit_metadata,
            commands::add_page_numbers,
            commands::watermark_pdf,
            qr_cmd::qr_generate,
            qr_cmd::qr_decode_image,
            commands::annotate_pdf,
            commands::pdf_list_annotations,
            commands::pdf_annotate_editable,
            commands::pdf_edit_annotations,
            commands::redact_pdf,
            commands::detect_sensitive_text,
            commands::redact_certificate_build,
            commands::redact_certificate_embed,
            commands::redact_certificate_verify,
            evidence::evidence_bundle_build,
            evidence::evidence_bundle_verify,
            evidence::evidence_match_originals,
            provenance::pdf_provenance_read,
            provenance::pdf_provenance_write,
            provenance::provenance_read_chain,
            provenance::provenance_write,
            person_cards::person_card_list,
            person_cards::person_card_save,
            person_cards::person_card_delete,
            privacy_lock::privacy_lock_status,
            privacy_lock::privacy_lock_configure,
            privacy_lock::privacy_lock_verify_pin,
            privacy_lock::privacy_lock_clear,
            privacy_lock::privacy_lock_biometric_unlock,
            commands::detect_redaction_matches,
            commands::pdf_set_outline,
            commands::stamp_pdf,
            commands::nup_pdf,
            commands::pdf_booklet,
            commands::pdf_poster,
            commands::pdf_fix_accessibility,
            commands::compare_pdfs,
            compare_export::pdf_export_compare_report,
            commands::inspect_document,
            signatures::signature_save,
            signatures::signature_list,
            signatures::signature_delete,
            recipes::recipe_save,
            recipes::recipe_list,
            recipes::recipe_delete,
            recipes::recipe_run,
            recipes::watched_folder_get,
            recipes::watched_folder_set,
            recipes::watched_folder_scan,
            recipes::watched_folder_start,
            recipes::watched_folder_stop,
            recipes::watched_folder_status,
            sign::pdf_archive_validation_data,
            sign::pdf_sign,
            sign::udf_sign,
            sign::pdf_verify_signatures,
            sign::pdf_verify_signatures_online,
            verify_batch::pdf_verify_batch,
            sign::pdf_list_signing_certificates,
            trust_store::trust_store_list,
            trust_store::trust_store_add,
            trust_store::trust_store_remove,
            pdf_attachments::pdf_list_attachments,
            pdf_attachments::pdf_extract_attachment,
            pdf_attachments::pdf_embed_attachment,
            pdf_attachments::pdf_remove_attachment,
            pdf_v3::sanitize_pdf,
            pdf_v3::pdf_repair,
            pdf_v3::pdf_linearize,
            pdf_v3::flatten_pdf,
            pdf_v3::pdfa_validate,
            pdf_v3::pdfa_convert,
            pdf_v3::pdf_list_form_fields,
            pdf_v3::pdf_fill_form,
            pdf_v3::pdf_validate_form,
            pdf_form_batch::pdf_fill_form_batch,
            pdf_form_builder::pdf_create_form_fields,
            pdf_v3::pdf_list_objects,
            pdf_v3::pdf_edit_objects,
            pdf_v3::pdf_list_text_runs,
            pdf_v3::pdf_reader_text_runs,
            pdf_v3::pdf_edit_text_runs,
        ])
        // The IPC is JSON, so a u64 always reaches the front end as a JS
        // number; the office models are serde_json::Value, whose i64 no
        // per-field override can reach.
        .dangerously_cast_bigints_to_number()
        .export(specta_typescript::Typescript::default(), path)
        .map_err(|error| error.to_string())
}
