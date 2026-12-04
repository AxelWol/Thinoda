use crate::{
    Paths,
    cloud::*,
    crash::*,
    credentials::*,
    fs::{atomic_write, backup_path, changed_since, conflict_copies, fingerprint},
    recovery::*,
    settings::*,
    single_instance::SingleInstance,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tempfile::TempDir;
use thinoda_core::Workbook;

// Keep test artifacts inside the permitted crate rather than the OS temp directory.
fn directory() -> TempDir {
    tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
}
fn paths(dir: &TempDir) -> Paths {
    Paths::from_root(dir.path())
}
fn meta(title: &str) -> SnapshotMeta {
    SnapshotMeta {
        title: title.into(),
        dirty: true,
        saved_at: 42,
        original_path: Some(PathBuf::from("map.xmind")),
        import_source: None,
    }
}
fn crash_session(manager: RecoveryManager) {
    assert!(manager.try_flush_for_crash());
    drop(manager);
}

#[test]
fn recovery_preserves_import_source_and_accepts_older_metadata() {
    let mut metadata = meta("Converted copy");
    metadata.import_source = Some(PathBuf::from("protected.mmap"));
    let bytes = Snapshot::to_bytes(metadata.clone(), &Workbook::default()).unwrap();
    let snapshot: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(snapshot.meta, metadata);
    let mut old = serde_json::to_value(&metadata).unwrap();
    old.as_object_mut().unwrap().remove("import_source");
    let restored: SnapshotMeta = serde_json::from_value(old).unwrap();
    assert!(restored.import_source.is_none());
    assert_eq!(restored.original_path, metadata.original_path);
}

#[test]
fn recovery_roundtrip_preserves_zone_and_presentation_frames() {
    let mut workbook = Workbook::default();
    let sheet = workbook.active_mut();
    let floating = sheet.add_floating("Floating", thinoda_core::Vec2::new(140.0, 160.0));
    let zone = sheet
        .create_zone(
            "Research",
            vec![floating],
            thinoda_core::Rect::from_min_size(
                thinoda_core::Vec2::new(100.0, 120.0),
                thinoda_core::Vec2::new(240.0, 180.0),
            ),
        )
        .unwrap();
    sheet
        .add_presentation_slide(
            "Research",
            thinoda_core::PresentationSource::Zone(zone),
            thinoda_core::Rect::from_min_size(
                thinoda_core::Vec2::new(90.0, 110.0),
                thinoda_core::Vec2::new(260.0, 200.0),
            ),
        )
        .unwrap();
    let bytes = Snapshot::to_bytes(SnapshotMeta::default(), &workbook).unwrap();
    let snapshot: Snapshot = serde_json::from_slice(&bytes).unwrap();
    snapshot.workbook.validate().unwrap();
    assert_eq!(snapshot.workbook, workbook);
}

fn mkdir(path: impl AsRef<Path>) {
    fs::create_dir_all(path).unwrap();
}
fn create(path: impl AsRef<Path>) {
    fs::write(path, b"test").unwrap();
}

#[derive(Default)]
struct MockCredentials {
    password: Mutex<Option<String>>,
    fail: bool,
    fail_delete: bool,
}

impl CredentialStore for MockCredentials {
    fn get_password(&self) -> std::result::Result<Option<String>, String> {
        if self.fail {
            return Err("credential store locked".into());
        }
        Ok(self.password.lock().unwrap().clone())
    }

    fn set_password(&self, password: &str) -> std::result::Result<(), String> {
        if self.fail {
            return Err("credential store locked".into());
        }
        *self.password.lock().unwrap() = Some(password.to_owned());
        Ok(())
    }

    fn delete_password(&self) -> std::result::Result<(), String> {
        if self.fail || self.fail_delete {
            return Err("credential store locked".into());
        }
        *self.password.lock().unwrap() = None;
        Ok(())
    }
}

#[test]
fn directories_are_created_on_demand() {
    let dir = directory();
    let paths = paths(&dir);
    assert!(!paths.config_dir.exists());
    assert_eq!(paths.config_dir, dir.path().join("config"));
    paths.ensure().unwrap();
    assert!(paths.config_dir.is_dir() && paths.data_dir.is_dir() && paths.cache_dir.is_dir());
}

#[test]
fn settings_defaults_and_empty_toml() {
    let defaults = Settings::default();
    let dir = directory();
    assert_eq!(Settings::load(&paths(&dir)).unwrap(), defaults);
    assert_eq!(toml::from_str::<Settings>("").unwrap(), defaults);
    assert_eq!(defaults.theme, ThemeMode::System);
    assert_eq!(defaults.language, Language::Auto);
    assert!(!defaults.enable_software_board_features);
    assert!(
        toml::from_str::<Settings>("enable_software_board_features = true")
            .unwrap()
            .enable_software_board_features
    );
    assert!(defaults.autosave && defaults.backup_on_save);
    assert!(!defaults.label_auto_sort);
    assert!(defaults.default_cjk_font.is_none());
    assert!(!defaults.show_alignment_guides);
    assert!((1..=2).contains(&defaults.recovery_interval_secs));
}

#[test]
fn invalid_layers_panel_position_is_rejected_when_loading_settings() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    fs::write(
        paths.config_dir.join("settings.toml"),
        "layers_panel_position = [nan, 20.0]",
    )
    .unwrap();
    assert_eq!(Settings::load(&paths).unwrap().layers_panel_position, None);
}

#[test]
fn settings_store_api_key_outside_toml_and_restore_from_mock_store() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let credentials = MockCredentials::default();
    let mut settings = Settings::default();
    settings.ai.api_key = "test-secret".into();
    settings
        .save_with_credentials(&paths, &credentials)
        .unwrap();

    let toml = fs::read_to_string(paths.config_dir.join("settings.toml")).unwrap();
    assert!(!toml.contains("test-secret"));
    assert!(toml.contains("api_key_stored = true"));
    assert_eq!(
        credentials.password.lock().unwrap().as_deref(),
        Some("test-secret")
    );
    assert!(!format!("{settings:?}").contains("test-secret"));

    let loaded = Settings::load_with_credentials(&paths, &credentials).unwrap();
    assert_eq!(loaded.settings.ai.api_key, "test-secret");
    assert!(loaded.settings.ai.credentials_ready);
}

#[test]
fn legacy_api_key_migrates_only_after_secure_store_write() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let settings_path = paths.config_dir.join("settings.toml");
    fs::write(&settings_path, "[ai]\napi_key = \"legacy-secret\"\n").unwrap();

    let credentials = MockCredentials::default();
    let loaded = Settings::load_with_credentials(&paths, &credentials).unwrap();
    assert!(loaded.warning.is_none());
    assert_eq!(loaded.settings.ai.api_key, "legacy-secret");
    assert!(loaded.settings.ai.api_key_stored && loaded.settings.ai.credentials_ready);
    assert_eq!(
        credentials.password.lock().unwrap().as_deref(),
        Some("legacy-secret")
    );
    assert!(
        !fs::read_to_string(settings_path)
            .unwrap()
            .contains("legacy-secret")
    );
}

#[test]
fn failed_legacy_migration_preserves_plaintext_and_blocks_ai_secret_use() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let settings_path = paths.config_dir.join("settings.toml");
    fs::write(&settings_path, "[ai]\napi_key = \"legacy-secret\"\n").unwrap();

    let credentials = MockCredentials {
        fail: true,
        ..MockCredentials::default()
    };
    let mut loaded = Settings::load_with_credentials(&paths, &credentials).unwrap();
    assert!(loaded.warning.is_some());
    assert!(loaded.credential_error.is_some());
    assert_eq!(loaded.settings.ai.api_key, "legacy-secret");
    assert!(!loaded.settings.ai.credentials_ready);
    assert!(
        fs::read_to_string(&settings_path)
            .unwrap()
            .contains("legacy-secret")
    );
    assert!(
        loaded
            .settings
            .save_with_credentials(&paths, &credentials)
            .is_err()
    );
    assert!(
        fs::read_to_string(settings_path)
            .unwrap()
            .contains("legacy-secret")
    );
}

#[test]
fn clearing_secure_api_key_deletes_entry_and_persists_nonsecret_marker() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let credentials = MockCredentials::default();
    let mut settings = Settings::default();
    settings.ai.api_key = "test-secret".into();
    settings
        .save_with_credentials(&paths, &credentials)
        .unwrap();

    settings.ai.api_key.clear();
    settings
        .save_with_credentials(&paths, &credentials)
        .unwrap();
    assert_eq!(*credentials.password.lock().unwrap(), None);
    assert!(!settings.ai.api_key_stored);
    assert!(
        !fs::read_to_string(paths.config_dir.join("settings.toml"))
            .unwrap()
            .contains("test-secret")
    );
}

#[test]
fn unavailable_store_preserves_saved_marker_without_deleting_unknown_secret() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let settings_path = paths.config_dir.join("settings.toml");
    fs::write(&settings_path, "[ai]\napi_key_stored = true\n").unwrap();

    let credentials = MockCredentials {
        fail: true,
        ..MockCredentials::default()
    };
    let mut loaded = Settings::load_with_credentials(&paths, &credentials).unwrap();
    assert!(loaded.warning.is_some());
    assert!(loaded.credential_error.is_some());
    assert!(!loaded.settings.ai.credentials_ready);
    assert!(loaded.settings.ai.api_key_stored);
    loaded
        .settings
        .save_with_credentials(&paths, &credentials)
        .unwrap();
    assert!(loaded.settings.ai.api_key_stored);
    assert!(!loaded.settings.ai.credentials_ready);
}

#[test]
fn failed_secure_delete_preserves_saved_file_and_credential() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let settings_path = paths.config_dir.join("settings.toml");
    fs::write(&settings_path, "[ai]\napi_key_stored = true\n").unwrap();
    let credentials = MockCredentials {
        password: Mutex::new(Some("test-secret".into())),
        ..MockCredentials::default()
    };
    let mut settings = Settings::load_with_credentials(&paths, &credentials)
        .unwrap()
        .settings;
    let original_toml = fs::read_to_string(&settings_path).unwrap();
    settings.ai.api_key.clear();
    let credentials = MockCredentials {
        password: Mutex::new(Some("test-secret".into())),
        fail_delete: true,
        ..MockCredentials::default()
    };

    assert!(
        settings
            .save_with_credentials(&paths, &credentials)
            .is_err()
    );
    assert_eq!(
        credentials.password.lock().unwrap().as_deref(),
        Some("test-secret")
    );
    assert_eq!(fs::read_to_string(settings_path).unwrap(), original_toml);
}

#[test]
fn template_recents_are_bounded_deduplicated_validated_and_independent_of_files() {
    let dir = directory();
    let paths = paths(&dir);
    paths.ensure().unwrap();
    let mut settings = Settings::default();
    let path = dir.path().join("original.thinoda");
    create(&path);
    settings.add_recent(&path);
    let files = settings.recent_files.clone();
    for template in thinoda_core::templates::TEMPLATES {
        settings.add_recent_template(template.id);
    }
    assert_eq!(settings.recent_templates.len(), 8);
    settings.add_recent_template("swot");
    settings.add_recent_template("swot");
    assert_eq!(settings.recent_templates[0], "swot");
    assert_eq!(
        settings
            .recent_templates
            .iter()
            .filter(|&id| id == "swot")
            .count(),
        1
    );
    settings.add_recent_template("unknown-template");
    assert_eq!(settings.recent_templates[0], "swot");
    assert_eq!(settings.recent_files, files);
    settings.save(&paths).unwrap();
    assert_eq!(Settings::load(&paths).unwrap(), settings);
    let legacy: Settings = toml::from_str("language = \"english\"").unwrap();
    assert!(legacy.recent_templates.is_empty());
    assert!(!legacy.markup_preview);
}

#[test]
fn every_language_roundtrips_without_resetting_other_preferences() {
    let dir = directory();
    let paths = paths(&dir);
    for language in Language::ALL {
        let settings = Settings {
            language,
            theme: ThemeMode::Dark,
            ui_scale: 1.25,
            ..Settings::default()
        };
        settings.save(&paths).unwrap();
        assert_eq!(Settings::load(&paths).unwrap(), settings);
    }
    for legacy in ["auto", "english", "german"] {
        let settings: Settings = toml::from_str(&format!("language = \"{legacy}\"")).unwrap();
        assert!(matches!(
            settings.language,
            Language::Auto | Language::English | Language::German
        ));
    }
}

#[test]
fn settings_roundtrip_every_field() {
    let dir = directory();
    let paths = paths(&dir);
    let mut settings = Settings {
        theme: ThemeMode::Dark,
        language: Language::German,
        autosave: false,
        autosave_interval_secs: 60,
        recovery_interval_secs: 2,
        backup_on_save: false,
        default_structure: "logic_chart".into(),
        default_theme: "ocean".into(),
        ui_scale: 1.5,
        show_status_bar: false,
        ribbon_collapsed: true,
        show_format_panel: false,
        show_topic_toolbar: false,
        show_topic_add_buttons: false,
        markup_preview: true,
        layers_panel_position: Some([220.0, 100.0]),
        default_cjk_font: Some("Noto Sans CJK JP".into()),
        show_alignment_guides: true,
        label_auto_sort: true,
        initial_canvas_zoom: 0.8,
        reuse_last_structure: true,
        reuse_last_theme: true,
        snap_to_grid: true,
        smooth_zoom: false,
        spell_check: true,
        check_for_updates: false,
        confirm_on_delete: false,
        icloud_documents: false,
        window: Some(WindowState {
            width: 900.0,
            height: 650.0,
            x: Some(-100.0),
            y: Some(20.0),
            maximized: true,
        }),
        last_open_dir: Some(dir.path().to_path_buf()),
        last_export_format: Some("svg".into()),
        cloud: CloudSettings {
            preferred_folder: Some(dir.path().join("cloud")),
            show_cloud_badges: false,
            ..Default::default()
        },
        ..Settings::default()
    };
    settings
        .shortcuts_overrides
        .insert("save".into(), "Ctrl+Shift+S".into());
    settings.shortcuts_overrides.extend([
        ("file.save".into(), "Ctrl+Alt+F8".into()),
        ("0".into(), "".into()),
        ("future.command".into(), "unknown-format".into()),
    ]);
    settings.add_recent(dir.path().join("ÃƒÂ¤ map.xmind"));
    settings.pin_recent(dir.path().join("ÃƒÂ¤ map.xmind"), true);
    settings.save(&paths).unwrap();
    assert_eq!(Settings::load(&paths).unwrap(), settings);
}

#[test]
fn broken_settings_are_preserved_with_warning() {
    let dir = directory();
    let paths = paths(&dir);
    mkdir(&paths.config_dir);
    let file = paths.config_dir.join("settings.toml");
    fs::write(&file, "theme = [broken").unwrap();
    let loaded = Settings::load_with_warning(&paths).unwrap();
    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.warning.is_some());
    assert!(!file.exists());
    let entries: Vec<_> = fs::read_dir(&paths.config_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 1);
    assert!(
        entries[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("settings.toml.broken-")
    );
    assert_eq!(fs::read_to_string(&entries[0]).unwrap(), "theme = [broken");
    settings_invalid_utf8(&paths);
}

fn settings_invalid_utf8(paths: &Paths) {
    fs::write(paths.config_dir.join("settings.toml"), [255, 254]).unwrap();
    assert!(
        Settings::load_with_warning(paths)
            .unwrap()
            .warning
            .is_some()
    );
    assert_eq!(fs::read_dir(&paths.config_dir).unwrap().count(), 2);
}

#[test]
fn settings_unknown_fields_and_nested_defaults() {
    let settings: Settings = toml::from_str("future_option = true\n[cloud]\nfuture_cloud = 42\n[window]\nmaximized = true\nfuture_window = 'yes'").unwrap();
    assert!(settings.cloud.show_cloud_badges);
    assert!(settings.window.unwrap().maximized);
    assert_eq!(settings.language, Language::Auto);
    assert!(settings.show_topic_toolbar && settings.show_topic_add_buttons);
    assert_eq!(settings.initial_canvas_zoom, 1.0);
    assert!(!settings.reuse_last_structure && !settings.reuse_last_theme);
}

#[test]
fn initial_canvas_zoom_is_normalized_without_affecting_ui_scale() {
    let dir = directory();
    let paths = paths(&dir);
    for (value, expected) in [(0.0, 0.1), (8.0, 5.0), (f32::NAN, 1.0)] {
        let settings = Settings {
            initial_canvas_zoom: value,
            ui_scale: 1.5,
            ..Settings::default()
        };
        settings.save(&paths).unwrap();
        let loaded = Settings::load(&paths).unwrap();
        assert_eq!(loaded.initial_canvas_zoom, expected);
        assert_eq!(loaded.ui_scale, 1.5);
    }
}

#[test]
fn recent_order_cap_pinning_and_deduplication() {
    let mut settings = Settings::default();
    settings.add_recent("pinned.xmind");
    settings.pin_recent("pinned.xmind", true);
    for i in 0..30 {
        settings.add_recent(format!("map{i}.xmind"));
    }
    assert_eq!(settings.recent_files.len(), 20);
    assert_eq!(settings.recent_files[0].path, PathBuf::from("pinned.xmind"));
    assert_eq!(settings.recent_files[1].path, PathBuf::from("map29.xmind"));
    settings.add_recent("map20.xmind");
    assert_eq!(settings.recent_files[1].path, PathBuf::from("map20.xmind"));
    assert_eq!(
        settings
            .recent_files
            .iter()
            .filter(|r| r.path == Path::new("map20.xmind"))
            .count(),
        1
    );
    settings.add_recent("pinned.xmind");
    assert!(settings.recent_files[0].pinned);
    settings.remove_recent("map20.xmind");
    assert_eq!(settings.recent_files.len(), 19);
    settings.clear_recent();
    assert!(settings.recent_files.is_empty());
}

#[test]
fn recent_existing_and_loaded_list_normalization() {
    let dir = directory();
    let paths = paths(&dir);
    let existing = dir.path().join("map.xmind");
    create(&existing);
    let mut settings = Settings {
        recent_files: (0..25)
            .map(|i| RecentFile {
                path: PathBuf::from(format!("map{i}")),
                opened_at: i,
                pinned: i == 0,
            })
            .collect(),
        ..Settings::default()
    };
    settings.recent_files.push(RecentFile {
        path: existing.clone(),
        opened_at: 99,
        pinned: false,
    });
    settings.recent_files.push(RecentFile {
        path: existing.clone(),
        opened_at: 80,
        pinned: false,
    });
    settings.save(&paths).unwrap();
    let loaded = Settings::load(&paths).unwrap();
    assert_eq!(loaded.recent_files.len(), 20);
    assert!(loaded.recent_files[0].pinned);
    assert_eq!(loaded.existing_recent().len(), 1);
    assert_eq!(loaded.existing_recent()[0].path, existing);
}

#[test]
fn atomic_write_create_replace_backup_no_temporary_files() {
    let dir = directory();
    let file = dir.path().join("nested").join("map.xmind");
    atomic_write(&file, b"first", true).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"first");
    assert!(!backup_path(&file).exists());
    atomic_write(&file, b"second", true).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"second");
    assert_eq!(fs::read(backup_path(&file)).unwrap(), b"first");
    atomic_write(&file, b"third", true).unwrap();
    assert_eq!(fs::read(backup_path(&file)).unwrap(), b"second");
    atomic_write(&file, b"fourth", false).unwrap();
    assert_eq!(fs::read(backup_path(&file)).unwrap(), b"second");
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 2);
}

#[test]
fn atomic_write_error_cleans_temporary_file_and_preserves_target() {
    let dir = directory();
    let target = dir.path().join("target");
    mkdir(&target);
    create(target.join("child"));
    let error = atomic_write(&target, b"no", false).unwrap_err();
    assert!(error.to_string().contains("read-only or in use"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(target.join("child").exists());
}

#[test]
fn fingerprints_detect_replacement_and_deletion() {
    let dir = directory();
    let file = dir.path().join("map");
    atomic_write(&file, b"first", false).unwrap();
    let old = fingerprint(&file).unwrap();
    assert!(!changed_since(&old).unwrap());
    atomic_write(&file, b"changed length", false).unwrap();
    assert!(old.changed_since().unwrap());
    let current = fingerprint(&file).unwrap();
    fs::remove_file(&file).unwrap();
    assert!(changed_since(&current).unwrap());
}

#[test]
fn conflict_copy_patterns_and_false_positives() {
    let dir = directory();
    let names = [
        "map.xmind",
        "map (conflicted copy 2026).xmind",
        "map (Alice's conflicted copy 2026).xmind",
        "map-DESKTOP-XYZ.xmind",
        "map-LAPTOP-ABC.xmind",
        "map 2.xmind",
        "map 10.xmind",
        "map 1.xmind",
        "map 0.xmind",
        "map2.xmind",
        "map (normal copy).xmind",
        "map (conflicted copy).txt",
        "mapping 2.xmind",
        "map-feature.xmind",
    ];
    for name in names {
        create(dir.path().join(name));
    }
    mkdir(dir.path().join("map 3.xmind"));
    let conflicts = conflict_copies(dir.path().join("map.xmind")).unwrap();
    assert_eq!(conflicts.len(), 6);
    assert!(conflicts.iter().any(|p| p.ends_with("map 2.xmind")));
    assert!(!conflicts.iter().any(|p| p.ends_with("map 1.xmind")));
}

#[test]
fn recovery_roundtrip_orphan_discard() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    let workbook = Workbook::default();
    manager.snapshot("doc-1", meta("First"), &workbook).unwrap();
    let session = manager.session_dir().to_path_buf();
    crash_session(manager);
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].docs.len(), 1);
    let doc = &orphans[0].docs[0];
    assert_eq!(doc.meta, meta("First"));
    assert_eq!(
        serde_json::to_value(doc.load().unwrap()).unwrap(),
        serde_json::to_value(workbook).unwrap()
    );
    assert!(
        RecoveryManager::find_orphans(&paths).is_empty(),
        "held orphan lease prevents double recovery"
    );
    doc.discard().unwrap();
    doc.discard().unwrap();
    assert!(!session.exists());
}

#[test]
fn own_live_session_is_not_orphan_and_finish_is_idempotent() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("live", meta("Live"), &Workbook::default())
        .unwrap();
    assert!(RecoveryManager::find_orphans(&paths).is_empty());
    manager.finish().unwrap();
    manager.finish().unwrap();
    assert!(!manager.session_dir().exists());
    assert!(manager.queue_snapshot("live", Vec::new()).is_err());
}

#[test]
fn recovery_queue_latest_flush_remove_and_multi_document() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    let workbook = Workbook::default();
    manager
        .queue_snapshot("doc1", Snapshot::to_bytes(meta("Old"), &workbook).unwrap())
        .unwrap();
    manager
        .queue_snapshot("doc1", Snapshot::to_bytes(meta("New"), &workbook).unwrap())
        .unwrap();
    manager
        .queue_snapshot(
            "doc2",
            Snapshot::to_bytes(meta("Other"), &workbook).unwrap(),
        )
        .unwrap();
    assert_eq!(
        fs::read_dir(manager.session_dir().join("docs"))
            .unwrap()
            .count(),
        0
    );
    manager.flush().unwrap();
    let snapshot: Snapshot = serde_json::from_slice(
        &fs::read(manager.session_dir().join("docs").join("doc1.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot.meta.title, "New");
    manager
        .queue_snapshot(
            "doc2",
            Snapshot::to_bytes(meta("Pending"), &workbook).unwrap(),
        )
        .unwrap();
    manager.remove("doc2").unwrap();
    manager.flush().unwrap();
    assert_eq!(
        fs::read_dir(manager.session_dir().join("docs"))
            .unwrap()
            .count(),
        1
    );
    crash_session(manager);
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans[0].docs.len(), 1);
    assert_eq!(orphans[0].docs[0].doc_key, "doc1");
    orphans[0].discard().unwrap();
}

#[test]
fn corrupted_and_invalid_workbooks_are_recoverable_errors_not_panics() {
    let dir = directory();
    let paths = paths(&dir);
    let session = paths.data_dir.join("recovery").join("dead-process");
    mkdir(session.join("docs"));
    fs::write(session.join("docs").join("corrupt.json"), b"{ not json").unwrap();
    fs::write(
        session.join("docs").join("invalid.json"),
        br#"{"meta":{},"workbook":{"sheets":[]}}"#,
    )
    .unwrap();
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].docs.len(), 2);
    for doc in &orphans[0].docs {
        assert!(doc.load().is_err());
    }
    orphans[0].discard().unwrap();
    assert!(!session.exists());
}

#[test]
fn recovery_after_process_exit_keeps_live_sessions_and_orphan_leases() {
    let dir = directory();
    let paths = paths(&dir);
    let live = RecoveryManager::start(&paths).unwrap();
    live.snapshot("live", meta("Still editing"), &Workbook::default())
        .unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::recovery_exit_child", "--test-threads=1"])
        .env("THINODA_RECOVERY_EXIT_ROOT", dir.path())
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(73),
        "child failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].docs.len(), 1);
    assert_eq!(orphans[0].docs[0].doc_key, "crashed");
    assert_eq!(orphans[0].docs[0].meta.title, "Persisted before exit");
    orphans[0].docs[0].load().unwrap();
    assert!(RecoveryManager::find_orphans(&paths).is_empty());
    let retained = orphans[0].docs[0].clone();
    drop(orphans);
    assert!(
        RecoveryManager::find_orphans(&paths).is_empty(),
        "a cloned recovery document must retain the orphan lease"
    );
    retained.discard().unwrap();
    assert!(RecoveryManager::find_orphans(&paths).is_empty());
    assert!(live.session_dir().join("docs").join("live.json").exists());
    live.finish().unwrap();
}

#[test]
fn recovery_exit_child() {
    let Some(root) = std::env::var_os("THINODA_RECOVERY_EXIT_ROOT") else {
        return;
    };
    let manager = RecoveryManager::start(&Paths::from_root(root)).unwrap();
    manager
        .queue_snapshot(
            "crashed",
            Snapshot::to_bytes(meta("Persisted before exit"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    assert!(manager.try_flush_for_crash());
    // Exit without Rust destructors: the next process must discover the snapshot.
    std::process::exit(73);
}

#[test]
fn empty_orphan_sessions_and_clean_drop_are_removed() {
    let dir = directory();
    let paths = paths(&dir);
    let empty = paths.data_dir.join("recovery").join("empty");
    mkdir(empty.join("docs"));
    assert!(RecoveryManager::find_orphans(&paths).is_empty());
    assert!(!empty.exists());
    let manager = RecoveryManager::start(&paths).unwrap();
    let session = manager.session_dir().to_path_buf();
    manager
        .snapshot("doc", meta("Clean"), &Workbook::default())
        .unwrap();
    drop(manager);
    assert!(!session.exists());
}

#[test]
fn discard_all_orphans_keeps_live_documents() {
    let dir = directory();
    let paths = paths(&dir);
    let live = RecoveryManager::start(&paths).unwrap();
    live.snapshot("live", meta("Live"), &Workbook::default())
        .unwrap();
    let dead = RecoveryManager::start(&paths).unwrap();
    dead.snapshot("dead", meta("Dead"), &Workbook::default())
        .unwrap();
    let dead_path = dead.session_dir().to_path_buf();
    crash_session(dead);
    RecoveryManager::discard_all_orphans(&paths).unwrap();
    assert!(!dead_path.exists());
    assert!(live.session_dir().join("docs").join("live.json").exists());
}

#[test]
fn recovery_rejects_traversal_keys() {
    let dir = directory();
    let manager = RecoveryManager::start(&paths(&dir)).unwrap();
    for key in ["", "../oops", "a/b", "a\\b", ".", "..", "a:b"] {
        assert!(manager.queue_snapshot(key, Vec::new()).is_err());
        assert!(manager.remove(key).is_err());
    }
}

// The panic hook is process-global, so the real test runs in a child process;
// otherwise panics from concurrently running tests would be captured as crash logs.
#[test]
fn panic_hook_logs_backtrace_and_flushes_pending_snapshot() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::panic_hook_child", "--test-threads=1"])
        .env("THINODA_PLATFORM_PANIC_CHILD", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "child failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn panic_hook_child() {
    if std::env::var_os("THINODA_PLATFORM_PANIC_CHILD").is_none() {
        return;
    }
    type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Send + Sync>;
    struct RestoreHook(Option<PanicHook>);
    impl Drop for RestoreHook {
        fn drop(&mut self) {
            if let Some(hook) = self.0.take() {
                std::panic::set_hook(hook);
            }
        }
    }
    let dir = directory();
    let paths = paths(&dir);
    let manager = Arc::new(RecoveryManager::start(&paths).unwrap());
    manager
        .queue_snapshot(
            "panic-doc",
            Snapshot::to_bytes(meta("Panic"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    let old = std::panic::take_hook();
    let restore = RestoreHook(Some(old));
    let chained = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&chained);
    std::panic::set_hook(Box::new(move |_| {
        flag.store(true, std::sync::atomic::Ordering::Release);
    }));
    install_panic_hook(paths.clone(), Some(Arc::clone(&manager)));
    let result = std::thread::spawn(|| panic!("intentional platform recovery test")).join();
    drop(restore);
    assert!(result.is_err());
    assert!(chained.load(std::sync::atomic::Ordering::Acquire));
    let logs = list_crash_logs(&paths).unwrap();
    assert_eq!(logs.len(), 1, "unexpected crash logs: {logs:?}");
    let content = fs::read_to_string(&logs[0].path).unwrap();
    assert!(content.contains("intentional platform recovery test"));
    assert!(content.contains("Location:"));
    assert!(content.contains(crate::system::arch()));
    assert!(content.contains("Recovery flushed: true"));
    assert!(
        last_crash_since(&paths, logs[0].timestamp)
            .unwrap()
            .is_some()
    );
    assert!(
        last_crash_since(&paths, logs[0].timestamp + 1)
            .unwrap()
            .is_none()
    );
    drop(manager);
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans[0].docs[0].doc_key, "panic-doc");
    orphans[0].docs[0].load().unwrap();
    orphans[0].discard().unwrap();
}

#[test]
fn crash_log_listing_ignores_unrelated_files() {
    let dir = directory();
    let paths = paths(&dir);
    assert!(list_crash_logs(&paths).unwrap().is_empty());
    let logs = paths.data_dir.join("crash-logs");
    mkdir(&logs);
    for name in [
        "crash-20-one.log",
        "crash-10.log",
        "unrelated.log",
        "crash-oops.log",
        "crash-30.txt",
    ] {
        create(logs.join(name));
    }
    let found = list_crash_logs(&paths).unwrap();
    assert_eq!(
        found.iter().map(|log| log.timestamp).collect::<Vec<_>>(),
        vec![20, 10]
    );
}

#[test]
fn cloud_windows_environment_and_drive_mounts() {
    let dir = directory();
    let mut env = CloudEnv::new(dir.path(), CloudOs::Windows);
    for (var, name) in [
        ("OneDrive", "onedrive"),
        ("OneDriveCommercial", "work"),
        ("OneDriveConsumer", "personal"),
    ] {
        let path = dir.path().join(name);
        mkdir(&path);
        env.vars.insert(var.into(), path.into_os_string());
    }
    for name in [
        "iCloudDrive",
        "Google Drive",
        "Box",
        "Nextcloud",
        "ownCloud",
    ] {
        mkdir(dir.path().join(name));
    }
    let drive = dir.path().join("drive-g");
    mkdir(drive.join("My Drive"));
    mkdir(drive.join("Meine Ablage"));
    env.drive_roots.push(drive);
    let folders = detect_cloud_folders_with(&env);
    assert_eq!(
        folders
            .iter()
            .filter(|f| f.provider == CloudProvider::OneDrive)
            .count(),
        3
    );
    assert_eq!(
        folders
            .iter()
            .filter(|f| f.provider == CloudProvider::GoogleDrive)
            .count(),
        3
    );
    assert!(folders.iter().any(|f| f.provider == CloudProvider::ICloud));
    assert!(folders.iter().all(|f| f.path.is_dir()));
}

#[test]
fn cloud_mac_storage_and_icloud() {
    let dir = directory();
    let env = CloudEnv::new(dir.path(), CloudOs::MacOs);
    let storage = dir.path().join("Library").join("CloudStorage");
    for name in [
        "OneDrive-Work",
        "OneDrive-Personal",
        "GoogleDrive-test@example.org",
        "Box-Box",
    ] {
        mkdir(storage.join(name));
    }
    mkdir(
        dir.path()
            .join("Library")
            .join("Mobile Documents")
            .join("com~apple~CloudDocs"),
    );
    let folders = detect_cloud_folders_with(&env);
    assert_eq!(folders.len(), 5);
    assert_eq!(
        folders
            .iter()
            .filter(|f| f.provider == CloudProvider::OneDrive)
            .count(),
        2
    );
    assert!(
        folders
            .iter()
            .any(|f| f.provider == CloudProvider::GoogleDrive)
    );
    assert!(folders.iter().any(|f| f.provider == CloudProvider::ICloud));
}

#[test]
fn cloud_linux_defaults_dropbox_info_and_nonexistent_paths() {
    let dir = directory();
    let mut env = CloudEnv::new(dir.path(), CloudOs::Linux);
    for name in [
        "OneDrive",
        "Dropbox",
        "Box",
        "Nextcloud",
        "ownCloud",
        "custom-business",
    ] {
        mkdir(dir.path().join(name));
    }
    mkdir(dir.path().join(".dropbox"));
    fs::write(
        dir.path().join(".dropbox").join("info.json"),
        serde_json::to_vec(&serde_json::json!({
            "personal": {"path": dir.path().join("Dropbox")},
            "business": {"path": dir.path().join("custom-business")},
            "missing": {"path": dir.path().join("not-installed")}
        }))
        .unwrap(),
    )
    .unwrap();
    env.vars.insert(
        "OneDrive".into(),
        dir.path().join("ignored-on-linux").into_os_string(),
    );
    let folders = detect_cloud_folders_with(&env);
    assert_eq!(folders.len(), 6);
    assert_eq!(
        folders
            .iter()
            .filter(|f| f.provider == CloudProvider::Dropbox)
            .count(),
        2
    );
}

#[test]
fn dropbox_windows_info_locations_and_corrupt_config() {
    let dir = directory();
    let mut env = CloudEnv::new(dir.path(), CloudOs::Windows);
    for var in ["APPDATA", "LOCALAPPDATA"] {
        let root = dir.path().join(var);
        mkdir(root.join("Dropbox"));
        let synced = dir.path().join(format!("sync-{var}"));
        mkdir(&synced);
        fs::write(
            root.join("Dropbox").join("info.json"),
            serde_json::to_vec(&serde_json::json!({"personal": {"path": synced}})).unwrap(),
        )
        .unwrap();
        env.vars.insert(var.into(), root.into_os_string());
    }
    mkdir(dir.path().join(".dropbox"));
    fs::write(
        dir.path().join(".dropbox").join("info.json"),
        "invalid json",
    )
    .unwrap();
    assert_eq!(detect_cloud_folders_with(&env).len(), 2);
}

#[test]
fn cloud_prefix_boundaries_case_and_nested_provider() {
    let dir = directory();
    let root = dir.path().join("Dropbox");
    mkdir(root.join("nested"));
    let folders = vec![
        CloudFolder {
            provider: CloudProvider::Dropbox,
            name: "Dropbox".into(),
            path: root.clone(),
        },
        CloudFolder {
            provider: CloudProvider::Box,
            name: "Nested".into(),
            path: root.join("nested"),
        },
    ];
    assert_eq!(
        provider_for_path(&folders, &root).unwrap().provider,
        CloudProvider::Dropbox
    );
    assert_eq!(
        provider_for_path(&folders, &root.join("nested").join("new.xmind"))
            .unwrap()
            .provider,
        CloudProvider::Box
    );
    // Save As can name several not-yet-created directories through a worktree
    // junction/drive alias. Resolve the existing ancestor, not only whole paths.
    assert_eq!(
        provider_for_path(
            &folders,
            &root
                .join("nested")
                .join("new-folder")
                .join("deeper")
                .join("new.xmind")
        )
        .unwrap()
        .provider,
        CloudProvider::Box
    );
    let canonical_root = fs::canonicalize(&root).unwrap();
    assert_eq!(
        provider_for_path(
            &folders,
            &root
                .join("nested")
                .join("missing")
                .join("..")
                .join("new.xmind")
        )
        .unwrap()
        .provider,
        CloudProvider::Box
    );
    assert_eq!(
        provider_for_path(&folders, &canonical_root.join("nested").join("new.xmind"))
            .unwrap()
            .provider,
        CloudProvider::Box
    );
    assert!(
        provider_for_path(
            &folders,
            &dir.path().join("Dropbox-other").join("map.xmind")
        )
        .is_none()
    );
    assert!(provider_for_path(&folders, &root.join("..").join("outside.xmind")).is_none());
    assert!(
        provider_for_path(
            &folders,
            &root
                .join("new-folder")
                .join("..")
                .join("..")
                .join("outside.xmind")
        )
        .is_none()
    );
    let upper = PathBuf::from(root.join("new.xmind").to_string_lossy().to_uppercase());
    assert!(provider_for_path_on_os(&folders, &upper, CloudOs::Windows).is_some());
    assert!(provider_for_path_on_os(&folders, &upper, CloudOs::MacOs).is_some());
    assert!(provider_for_path_on_os(&folders, &upper, CloudOs::Linux).is_none());
}

#[test]
fn single_instance_election_forward_poll_and_re_election() {
    let dir = directory();
    let paths = paths(&dir);
    let primary = SingleInstance::acquire(&paths).unwrap();
    assert!(primary.is_primary(), "first handle must be primary");
    let secondary = SingleInstance::acquire(&paths).unwrap();
    assert!(!secondary.is_primary(), "second handle must be secondary");
    assert!(secondary.poll().is_err(), "secondary must not poll");
    let file = dir.path().join("map with spaces.xmind");
    secondary.forward_open(&file).unwrap();
    assert_eq!(primary.poll().unwrap(), vec![file]);
    assert!(primary.poll().unwrap().is_empty(), "queue must be drained");
    drop(secondary);
    drop(primary);
    // A child process forked by a concurrent test may briefly share the lock
    // descriptor until it execs, so allow a short hand-off window.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if SingleInstance::acquire(&paths).unwrap().is_primary() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "re-election failed after primary was dropped"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn system_helpers_are_gui_independent_and_reject_unsafe_urls() {
    assert!(!crate::system::os_name().is_empty());
    assert!(!crate::system::arch().is_empty());
    assert_eq!(crate::system::app_version(), env!("CARGO_PKG_VERSION"));
    assert!(crate::system::open_url("file:///etc/passwd").is_err());
    assert!(crate::system::open_url("https://example.org\n").is_err());
    assert!(crate::system::open_url("javascript:alert(1)").is_err());
    assert!(crate::system::open_url("mailto:").is_err());
    assert!(crate::system::open_url("mailto:a@b.test\r\nX").is_err());
    for ok in [
        "https://github.com/AxelWol/Thinoda",
        "http://example.org",
        "HTTPS://EXAMPLE.ORG",
        "mailto:axelwolters@hotmail.com",
    ] {
        assert!(crate::system::is_openable_url(ok), "{ok}");
    }
    for bad in ["file:///etc/passwd", "ftp://x", "mailto:", "smb://h/s", ""] {
        assert!(!crate::system::is_openable_url(bad), "{bad}");
    }
}

#[test]
fn isolated_home_env_child() {
    if let Some(root) = std::env::var_os("THINODA_PLATFORM_TEST_HOME") {
        let paths = Paths::new().unwrap();
        assert_eq!(paths, Paths::from_root(root));
        assert!(crate::system::is_portable());
        paths.ensure().unwrap();
    }
}

#[test]
fn thinoda_home_overrides_platform_paths_without_mutating_test_environment() {
    let dir = directory();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("tests::isolated_home_env_child")
        .env("THINODA_HOME", dir.path())
        .env("THINODA_PLATFORM_TEST_HOME", dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.path().join("config").is_dir());
    assert!(dir.path().join("data").is_dir());
    assert!(dir.path().join("cache").is_dir());
}

#[test]
fn failed_recovery_flush_retains_pending_bytes_for_retry() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    assert!(!manager.last_flush_failed());
    assert!(!manager.has_unflushed_snapshots());
    let docs = manager.session_dir().join("docs");
    fs::remove_dir(&docs).unwrap();
    fs::write(&docs, b"blocking directory creation").unwrap();
    manager
        .queue_snapshot(
            "retry",
            Snapshot::to_bytes(meta("Retry"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    assert!(manager.has_unflushed_snapshots());
    assert!(manager.flush().is_err());
    assert!(manager.last_flush_failed());
    assert!(manager.has_unflushed_snapshots());
    fs::remove_file(&docs).unwrap();
    manager.flush().unwrap();
    assert!(!manager.last_flush_failed());
    assert!(!manager.has_unflushed_snapshots());
    let snapshot: Snapshot =
        serde_json::from_slice(&fs::read(docs.join("retry.json")).unwrap()).unwrap();
    assert_eq!(snapshot.meta.title, "Retry");
}

#[test]
fn recovery_pending_status_tracks_canceled_and_persisted_snapshots() {
    let dir = directory();
    let manager = RecoveryManager::start(&paths(&dir)).unwrap();
    let bytes = Snapshot::to_bytes(meta("Queued"), &Workbook::default()).unwrap();
    manager.queue_snapshot("one", bytes.clone()).unwrap();
    manager.queue_snapshot("two", bytes.clone()).unwrap();
    manager.remove("one").unwrap();
    assert!(manager.has_unflushed_snapshots());
    manager
        .persist_snapshot("two", meta("Persisted"), &Workbook::default())
        .unwrap();
    assert!(!manager.has_unflushed_snapshots());
    manager.queue_snapshot("one", bytes).unwrap();
    manager.remove("one").unwrap();
    assert!(!manager.has_unflushed_snapshots());
    manager.finish().unwrap();
}

#[test]
fn recovery_handoff_persistence_does_not_queue_failed_or_suspended_writes() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    let docs = manager.session_dir().join("docs");
    manager
        .queue_snapshot(
            "existing",
            Snapshot::to_bytes(meta("Previously queued"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    fs::remove_dir(&docs).unwrap();
    fs::write(&docs, b"blocker").unwrap();
    assert!(
        manager
            .persist_snapshot("abandoned", meta("Failed"), &Workbook::default())
            .is_err()
    );
    fs::remove_file(&docs).unwrap();
    manager.flush().unwrap();
    assert!(!docs.join("abandoned.json").exists());
    assert!(docs.join("existing.json").is_file());
    manager.suspend().unwrap();
    assert!(matches!(
        manager.persist_snapshot("suspended", meta("Suspended"), &Workbook::default()),
        Err(crate::Error::Suspended)
    ));
    manager.resume().unwrap();
    manager.flush().unwrap();
    assert!(!docs.join("suspended.json").exists());
    manager
        .queue_snapshot(
            "existing",
            Snapshot::to_bytes(meta("Stale queued"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    manager
        .persist_snapshot("existing", meta("Durable handoff"), &Workbook::default())
        .unwrap();
    manager.flush().unwrap();
    let snapshot: Snapshot =
        serde_json::from_slice(&fs::read(docs.join("existing.json")).unwrap()).unwrap();
    assert_eq!(snapshot.meta.title, "Durable handoff");
    manager.finish().unwrap();
    assert!(matches!(
        manager.persist_snapshot("closed", meta("Closed"), &Workbook::default()),
        Err(crate::Error::Finished)
    ));
}

#[test]
fn suspended_recovery_cannot_modify_a_claimed_orphan() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Before suspend"), &Workbook::default())
        .unwrap();
    manager.suspend().unwrap();
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    let snapshot = orphans[0].docs[0].path.clone();
    let original = fs::read(&snapshot).unwrap();
    manager
        .queue_snapshot(
            "doc",
            Snapshot::to_bytes(meta("Queued while suspended"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    assert!(matches!(manager.flush(), Err(crate::Error::Suspended)));
    assert!(!manager.try_flush_for_crash());
    assert!(matches!(
        manager.remove("doc"),
        Err(crate::Error::Suspended)
    ));
    assert!(manager.finish().is_err());
    assert_eq!(fs::read(&snapshot).unwrap(), original);
    drop(orphans);
    manager.resume().unwrap();
    manager.flush().unwrap();
    let restored: Snapshot = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    assert_eq!(restored.meta.title, "Queued while suspended");
    manager.finish().unwrap();
}

#[test]
fn dropping_suspended_recovery_does_not_delete_a_claimed_orphan() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Claimed elsewhere"), &Workbook::default())
        .unwrap();
    manager.suspend().unwrap();
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    drop(manager);
    orphans[0].docs[0].load().unwrap();
    orphans[0].discard().unwrap();
}

#[test]
fn dropping_an_unclaimed_suspended_recovery_preserves_the_snapshot() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Still recoverable"), &Workbook::default())
        .unwrap();
    manager.suspend().unwrap();
    drop(manager);
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].docs[0].meta.title, "Still recoverable");
    orphans[0].docs[0].load().unwrap();
    orphans[0].discard().unwrap();
}

#[test]
fn scanning_an_empty_suspended_session_does_not_prevent_resume() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager.suspend().unwrap();
    assert!(RecoveryManager::find_orphans(&paths).is_empty());
    manager.resume().unwrap();
    manager
        .snapshot("doc", meta("After resume"), &Workbook::default())
        .unwrap();
    manager.finish().unwrap();
}

#[test]
fn discarding_an_orphan_retires_the_suspended_session() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Discarded"), &Workbook::default())
        .unwrap();
    manager.suspend().unwrap();
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    orphans[0].discard().unwrap();
    assert!(manager.resume().is_err());
}

#[test]
fn failed_snapshot_removal_keeps_queued_bytes_for_retry() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    let blocked = manager.session_dir().join("docs").join("doc.json");
    mkdir(&blocked);
    manager
        .queue_snapshot(
            "doc",
            Snapshot::to_bytes(meta("Pending"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    assert!(manager.remove("doc").is_err());
    fs::remove_dir(&blocked).unwrap();
    manager.flush().unwrap();
    let snapshot: Snapshot = serde_json::from_slice(&fs::read(&blocked).unwrap()).unwrap();
    assert_eq!(snapshot.meta.title, "Pending");
    manager.finish().unwrap();
}

#[test]
fn orphan_cleanup_never_recursively_deletes_unrelated_files() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Orphan"), &Workbook::default())
        .unwrap();
    let extra = manager.session_dir().join("unrelated");
    fs::write(&extra, b"preserve").unwrap();
    manager.suspend().unwrap();
    let orphans = RecoveryManager::find_orphans(&paths);
    orphans[0].discard().unwrap();
    assert_eq!(fs::read(&extra).unwrap(), b"preserve");
    assert!(manager.resume().is_err());
}

#[test]
fn incomplete_discovery_preserves_and_reports_other_claimable_sessions() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Recoverable"), &Workbook::default())
        .unwrap();
    manager.suspend().unwrap();
    let invalid = paths.data_dir.join("recovery").join("invalid").join("docs");
    mkdir(invalid.join("not-a-file.json"));
    let discovery = RecoveryManager::discover_orphans(&paths);
    assert!(discovery.incomplete);
    assert_eq!(discovery.sessions.len(), 1);
    assert_eq!(discovery.sessions[0].docs[0].meta.title, "Recoverable");
    drop(discovery);
    assert!(RecoveryManager::discard_all_orphans(&paths).is_err());
    assert!(
        manager
            .session_dir()
            .join("docs")
            .join("doc.json")
            .is_file()
    );
    fs::remove_dir(invalid.join("not-a-file.json")).unwrap();
    let discovery = RecoveryManager::discover_orphans(&paths);
    assert!(!discovery.incomplete);
    assert_eq!(discovery.sessions.len(), 1);
    discovery.sessions[0].discard().unwrap();
}

#[test]
fn inaccessible_recovery_root_is_not_reported_as_empty_success() {
    let dir = directory();
    let paths = paths(&dir);
    mkdir(&paths.data_dir);
    fs::write(paths.data_dir.join("recovery"), b"not a directory").unwrap();
    let discovery = RecoveryManager::discover_orphans(&paths);
    assert!(discovery.incomplete);
    assert!(discovery.sessions.is_empty());
}

#[test]
fn failed_suspend_retains_the_live_lock_and_pending_snapshot() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = RecoveryManager::start(&paths).unwrap();
    manager
        .snapshot("doc", meta("Last persisted"), &Workbook::default())
        .unwrap();
    let blocked = manager.session_dir().join("docs").join("blocked.json");
    mkdir(&blocked);
    manager
        .queue_snapshot(
            "blocked",
            Snapshot::to_bytes(meta("Pending"), &Workbook::default()).unwrap(),
        )
        .unwrap();
    assert!(manager.suspend().is_err());
    assert!(manager.last_flush_failed());
    assert!(manager.has_unflushed_snapshots());
    assert!(
        RecoveryManager::find_orphans(&paths).is_empty(),
        "failed suspension must not expose stale snapshots as an orphan"
    );
    fs::remove_dir(&blocked).unwrap();
    manager.suspend().unwrap();
    assert!(!manager.last_flush_failed());
    assert!(!manager.has_unflushed_snapshots());
    let orphans = RecoveryManager::find_orphans(&paths);
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].docs.len(), 2);
    assert_eq!(orphans[0].docs[0].meta.title, "Pending");
    orphans[0].discard().unwrap();
}

#[test]
fn fingerprint_detects_same_length_modified_time_change() {
    let dir = directory();
    let file = dir.path().join("map");
    fs::write(&file, b"first").unwrap();
    let before = fingerprint(&file).unwrap();
    let handle = fs::OpenOptions::new().write(true).open(&file).unwrap();
    handle
        .set_modified(before.modified + std::time::Duration::from_secs(5))
        .unwrap();
    assert!(before.changed_since().unwrap());
}

#[test]
fn concurrent_queue_and_flush_preserve_latest_document() {
    let dir = directory();
    let paths = paths(&dir);
    let manager = Arc::new(RecoveryManager::start(&paths).unwrap());
    let writer = Arc::clone(&manager);
    let task = std::thread::spawn(move || {
        for i in 0..50 {
            writer
                .queue_snapshot(
                    "doc",
                    Snapshot::to_bytes(meta(&i.to_string()), &Workbook::default()).unwrap(),
                )
                .unwrap();
        }
    });
    for _ in 0..10 {
        manager.flush().unwrap();
    }
    task.join().unwrap();
    manager.flush().unwrap();
    let snapshot: Snapshot = serde_json::from_slice(
        &fs::read(manager.session_dir().join("docs").join("doc.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot.meta.title, "49");
}

#[test]
fn duplicate_loaded_recents_merge_pinning_and_latest_timestamp() {
    let dir = directory();
    let paths = paths(&dir);
    let settings = Settings {
        recent_files: vec![
            RecentFile {
                path: "map.xmind".into(),
                opened_at: 10,
                pinned: true,
            },
            RecentFile {
                path: "map.xmind".into(),
                opened_at: 30,
                pinned: false,
            },
            RecentFile {
                path: "other.xmind".into(),
                opened_at: 20,
                pinned: true,
            },
        ],
        ..Settings::default()
    };
    settings.save(&paths).unwrap();
    let loaded = Settings::load(&paths).unwrap();
    assert_eq!(loaded.recent_files.len(), 2);
    assert_eq!(loaded.recent_files[0].path, PathBuf::from("map.xmind"));
    assert_eq!(loaded.recent_files[0].opened_at, 30);
    assert!(loaded.recent_files[0].pinned);
}
