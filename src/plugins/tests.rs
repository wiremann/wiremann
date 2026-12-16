use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use super::PluginManager;
use crate::plugins::{PluginRuntimeState, PluginUiContext};
use gpui::ParentElement;
use wiremann_plugin_api::{PlaybackState, PluginEvent, TrackKey};

const _: () = assert!(cfg!(panic = "unwind"), "panic test requires unwind mode");

static NEXT_TEST: AtomicU64 = AtomicU64::new(0);
static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let id = NEXT_TEST.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "wiremann-plugin-runtime-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_manifest(plugin_id: &str, library_name: &str) -> String {
    format!(
        r#"
id = "{plugin_id}"
name = "Wiremann test plugin"
version = "1.0.0"
author = "Wiremann test"
description = "Fixture plugin used for lifecycle tests"
api_version = {}
abi_revision = {}
target = "{}"
library = "lib/{library_name}"
events = ["track_changed", "playback_state_changed"]
"#,
        wiremann_plugin_api::API_VERSION,
        wiremann_plugin_api::ABI_REVISION,
        wiremann_plugin_api::TARGET_TRIPLE,
    )
}

fn library_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "wiremann_test_plugin.dll"
    } else if cfg!(target_os = "macos") {
        "libwiremann_test_plugin.dylib"
    } else {
        "libwiremann_test_plugin.so"
    }
}

fn build_fixture(target_dir: &Path, feature: Option<&str>, plugin_id: &str, destination: &Path) {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = repo_root.join("test-plugins/logging-plugin/Cargo.toml");
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--target-dir")
        .arg(target_dir);
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        command.arg("--release");
        "release"
    };
    if let Some(feature) = feature {
        command
            .arg("--no-default-features")
            .arg("--features")
            .arg(format!("gpui-test-support,{feature}"));
    } else {
        command.arg("--features").arg("gpui-test-support");
    }
    let output = command
        .output()
        .expect("failed to invoke Cargo for test plugin");
    assert!(
        output.status.success(),
        "plugin fixture build failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let library_name = library_filename();
    fs::create_dir_all(destination.join("lib")).unwrap();
    fs::copy(
        target_dir.join(profile).join(library_name),
        destination.join("lib").join(library_name),
    )
    .unwrap();
    fs::write(
        destination.join("wiremann-plugin.toml"),
        fixture_manifest(plugin_id, library_name),
    )
    .unwrap();
}

fn package(root: &Path) -> PathBuf {
    package_with_id(root, "org.wiremann.example.logger")
}

fn package_with_id(root: &Path, plugin_id: &str) -> PathBuf {
    root.join(plugin_id).join("1.0.0")
}

fn set_plugin_environment(mode: &str, log_path: &Path) {
    // This integration test is intentionally a single serial test so these
    // process-wide fixture settings cannot race another test.
    unsafe {
        std::env::set_var("WIREMANN_TEST_PLUGIN_MODE", mode);
        std::env::set_var("WIREMANN_TEST_PLUGIN_LOG", log_path);
    }
}

fn wait_for(predicate: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if predicate() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(predicate(), "timed out waiting for plugin state");
}

fn read_log(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn ui_context(accent: gpui::Rgba) -> PluginUiContext {
    let surface = gpui::rgb(0x222226);
    let text = gpui::rgb(0xf0f0f0);
    let muted = gpui::rgb(0xa0a0a0);
    let border = gpui::rgb(0x555555);
    PluginUiContext {
        theme: wiremann_plugin_api::ui::PluginTheme {
            font_family: "Space Grotesk",
            background: surface,
            surface,
            surface_hover: border,
            text,
            muted_text: muted,
            border,
            accent,
            destructive: accent,
            input_background: surface,
            input_focus_border: accent,
            input_text: text,
            input_placeholder: muted,
            input_caret: text,
            input_selection: accent,
            dropdown_background: surface,
            dropdown_selected_background: accent,
            dropdown_hover_background: border,
            toggle_thumb_active: text,
            toggle_thumb_inactive: muted,
        },
    }
}

#[test]
fn dynamic_plugin_lifecycle_and_failure_isolation() {
    let _env_lock = TEST_ENV_LOCK.lock().unwrap();
    let temp = TestDir::new();
    let target_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/plugin-test-build");
    let plugin_root = temp.path().join("plugins");
    let package_dir = package(&plugin_root);

    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package_dir,
    );
    let log_path = temp.path().join("success.log");
    set_plugin_environment("", &log_path);
    let manager = PluginManager::load_from_root(&plugin_root);
    assert_eq!(manager.loaded_plugin_count(), 1);
    wait_for(|| manager.is_active("org.wiremann.example.logger"));
    assert!(read_log(&log_path).contains("initialized"));

    let publisher = manager.publisher();
    assert!(publisher.publish(PluginEvent::TrackChanged {
        track: TrackKey([0x2a; 16]),
    }));
    assert!(publisher.publish(PluginEvent::PlaybackStateChanged {
        state: PlaybackState::Playing,
    }));
    wait_for(|| {
        let log = read_log(&log_path);
        log.contains("track changed: 2a2a") && log.contains("playback state changed: Playing")
    });

    let refresh_id = "org.wiremann.example.refreshed";
    build_fixture(
        &target_dir,
        None,
        refresh_id,
        &package_with_id(&plugin_root, refresh_id),
    );
    set_plugin_environment("", &temp.path().join("refresh.log"));
    assert!(manager.refresh() >= 1);
    wait_for(|| manager.is_active(refresh_id));

    let before_disable = read_log(&log_path);
    assert!(manager.disable("org.wiremann.example.logger"));
    assert!(!manager.is_active("org.wiremann.example.logger"));
    assert!(publisher.publish(PluginEvent::TrackChanged {
        track: TrackKey([0x3b; 16]),
    }));
    thread::sleep(Duration::from_millis(100));
    assert_eq!(read_log(&log_path), before_disable + "disabled\n");
    assert!(manager.enable("org.wiremann.example.logger"));
    wait_for(|| manager.is_active("org.wiremann.example.logger"));
    let reenabled_log = read_log(&log_path);
    assert_eq!(reenabled_log.matches("initialized\n").count(), 1);
    assert!(reenabled_log.contains("enabled:2\n"));
    assert!(
        manager
            .plugins()
            .iter()
            .any(|plugin| plugin.id == "org.wiremann.example.logger"
                && plugin.state == PluginRuntimeState::Enabled)
    );
    assert!(publisher.publish(PluginEvent::TrackChanged {
        track: TrackKey([0x44; 16]),
    }));
    wait_for(|| read_log(&log_path).contains("track changed: 444444"));
    assert_eq!(manager.loaded_plugin_count(), 2);
    manager.shutdown();
    assert!(!publisher.publish(PluginEvent::TrackChanged {
        track: TrackKey([0x4c; 16]),
    }));
    assert_eq!(manager.loaded_plugin_count(), 2);
    assert_eq!(
        manager.plugin_abi_after_shutdown("org.wiremann.example.logger"),
        Some(wiremann_plugin_api::PluginAbiInfo::current())
    );
    assert!(read_log(&log_path).ends_with("disabled\nshutdown\n"));

    let initially_disabled_root = temp.path().join("initially-disabled");
    let initially_disabled_log = temp.path().join("initially-disabled.log");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&initially_disabled_root),
    );
    set_plugin_environment("", &initially_disabled_log);
    let disabled_ids = std::collections::BTreeSet::from(["org.wiremann.example.logger".to_owned()]);
    let initially_disabled_manager =
        PluginManager::load_from_roots_with_disabled(&[initially_disabled_root], &disabled_ids);
    assert!(!initially_disabled_manager.is_active("org.wiremann.example.logger"));
    assert!(!read_log(&initially_disabled_log).contains("initialized\n"));
    assert!(initially_disabled_manager.enable("org.wiremann.example.logger"));
    wait_for(|| initially_disabled_manager.is_active("org.wiremann.example.logger"));
    assert!(initially_disabled_manager.disable("org.wiremann.example.logger"));
    wait_for(|| {
        initially_disabled_manager
            .plugins()
            .iter()
            .any(|plugin| plugin.state == PluginRuntimeState::Disabled)
    });
    initially_disabled_manager.shutdown();
    assert_eq!(
        read_log(&initially_disabled_log)
            .matches("initialized\n")
            .count(),
        1
    );
    assert_eq!(
        read_log(&initially_disabled_log)
            .matches("disabled\n")
            .count(),
        1
    );
    assert!(read_log(&initially_disabled_log).ends_with("disabled\nshutdown\n"));

    let user_root = temp.path().join("user-plugins");
    let bundled_root = temp.path().join("bundled-plugins");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&user_root),
    );
    let newer_package = user_root.join("org.wiremann.example.logger/2.0.0");
    fs::create_dir_all(newer_package.join("lib")).unwrap();
    fs::copy(
        package(&user_root).join("lib").join(library_filename()),
        newer_package.join("lib").join(library_filename()),
    )
    .unwrap();
    let newer_manifest = fixture_manifest("org.wiremann.example.logger", library_filename())
        .replace("version = \"1.0.0\"", "version = \"2.0.0\"");
    fs::write(newer_package.join("wiremann-plugin.toml"), newer_manifest).unwrap();
    set_plugin_environment("", &temp.path().join("versioned.log"));
    let versioned_manager = PluginManager::load_from_root(&user_root);
    assert_eq!(versioned_manager.loaded_plugin_count(), 1);
    assert!(
        !versioned_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("duplicate plugin id"))
    );
    wait_for(|| versioned_manager.is_active("org.wiremann.example.logger"));
    versioned_manager.shutdown();

    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&bundled_root),
    );
    set_plugin_environment("", &temp.path().join("duplicate.log"));
    let duplicate_manager = PluginManager::load_from_roots(&[user_root.clone(), bundled_root]);
    assert_eq!(duplicate_manager.loaded_plugin_count(), 1);
    assert!(
        duplicate_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("duplicate plugin id"))
    );
    wait_for(|| duplicate_manager.is_active("org.wiremann.example.logger"));
    duplicate_manager.shutdown();

    let broken_user_root = temp.path().join("broken-user-plugins");
    let fallback_bundled_root = temp.path().join("fallback-bundled-plugins");
    let broken_package = package(&broken_user_root);
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &broken_package,
    );
    fs::remove_file(broken_package.join("lib").join(library_filename())).unwrap();
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&fallback_bundled_root),
    );
    set_plugin_environment("", &temp.path().join("fallback.log"));
    let fallback_manager =
        PluginManager::load_from_roots(&[broken_user_root, fallback_bundled_root]);
    assert_eq!(fallback_manager.loaded_plugin_count(), 1);
    assert!(
        fallback_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("cannot resolve plugin library"))
    );
    wait_for(|| fallback_manager.is_active("org.wiremann.example.logger"));
    fallback_manager.shutdown();

    let bad_manifest_root = temp.path().join("bad-manifest");
    let bad_manifest_dir = package(&bad_manifest_root);
    fs::create_dir_all(&bad_manifest_dir).unwrap();
    let bad_manager = PluginManager::load_from_root(&bad_manifest_root);
    assert!(
        bad_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("cannot read plugin manifest"))
    );
    bad_manager.shutdown();

    fs::write(
        bad_manifest_dir.join("wiremann-plugin.toml"),
        "id = [ malformed",
    )
    .unwrap();
    let malformed_manager = PluginManager::load_from_root(&bad_manifest_root);
    assert!(
        malformed_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("invalid plugin manifest"))
    );
    malformed_manager.shutdown();

    let healthy_sibling = package_with_id(&bad_manifest_root, "org.wiremann.example.healthy");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.healthy",
        &healthy_sibling,
    );
    set_plugin_environment("", &temp.path().join("healthy-sibling.log"));
    let isolated_manager = PluginManager::load_from_root(&bad_manifest_root);
    assert_eq!(isolated_manager.loaded_plugin_count(), 1);
    wait_for(|| !isolated_manager.failures().is_empty());
    wait_for(|| isolated_manager.is_active("org.wiremann.example.healthy"));
    isolated_manager.shutdown();

    let missing_symbol_root = temp.path().join("missing-symbol");
    build_fixture(
        &target_dir,
        Some("missing-abi"),
        "org.wiremann.example.logger",
        &package(&missing_symbol_root),
    );
    let missing_symbol_manager = PluginManager::load_from_root(&missing_symbol_root);
    assert!(
        missing_symbol_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("missing required ABI symbol"))
    );
    missing_symbol_manager.shutdown();

    let missing_create_root = temp.path().join("missing-create");
    build_fixture(
        &target_dir,
        Some("missing-create"),
        "org.wiremann.example.logger",
        &package(&missing_create_root),
    );
    let missing_create_manager = PluginManager::load_from_root(&missing_create_root);
    assert!(
        missing_create_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("missing required create symbol"))
    );
    missing_create_manager.shutdown();

    let mismatch_root = temp.path().join("abi-mismatch");
    let mismatch_log = temp.path().join("abi-mismatch.log");
    set_plugin_environment("", &mismatch_log);
    build_fixture(
        &target_dir,
        Some("abi-mismatch"),
        "org.wiremann.example.logger",
        &package(&mismatch_root),
    );
    let mismatch_manager = PluginManager::load_from_root(&mismatch_root);
    assert!(
        mismatch_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("plugin ABI mismatch"))
    );
    assert_eq!(mismatch_manager.loaded_plugin_count(), 0);
    assert!(
        !mismatch_log.exists(),
        "ABI mismatch must be rejected before construction"
    );
    mismatch_manager.shutdown();

    let init_fail_root = temp.path().join("init-failure");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&init_fail_root),
    );
    let init_fail_log = temp.path().join("init-failure.log");
    set_plugin_environment("initialize-error", &init_fail_log);
    let init_fail_manager = PluginManager::load_from_root(&init_fail_root);
    wait_for(|| {
        init_fail_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("plugin initialization failed"))
    });
    assert!(!init_fail_manager.is_active("org.wiremann.example.logger"));
    init_fail_manager.shutdown();
    let init_fail_contents = read_log(&init_fail_log);
    assert!(!init_fail_contents.contains("disabled\n"));
    assert!(!init_fail_contents.contains("shutdown\n"));

    let enable_fail_root = temp.path().join("enable-failure");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&enable_fail_root),
    );
    let enable_fail_log = temp.path().join("enable-failure.log");
    set_plugin_environment("enable-error", &enable_fail_log);
    let enable_fail_manager = PluginManager::load_from_root(&enable_fail_root);
    wait_for(|| {
        enable_fail_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("plugin activation failed"))
    });
    let enable_fail_contents = read_log(&enable_fail_log);
    assert!(enable_fail_contents.contains("initialized\n"));
    assert!(enable_fail_contents.contains("disabled\n"));
    enable_fail_manager.shutdown();
    assert!(read_log(&enable_fail_log).ends_with("shutdown\n"));

    let disable_fail_root = temp.path().join("disable-failure");
    let disable_fail_log = temp.path().join("disable-failure.log");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&disable_fail_root),
    );
    set_plugin_environment("disable-error", &disable_fail_log);
    let disable_fail_manager = PluginManager::load_from_root(&disable_fail_root);
    wait_for(|| disable_fail_manager.is_active("org.wiremann.example.logger"));
    assert!(disable_fail_manager.disable("org.wiremann.example.logger"));
    wait_for(|| {
        disable_fail_manager
            .plugins()
            .iter()
            .any(|plugin| plugin.state == PluginRuntimeState::Failed)
    });
    assert!(!disable_fail_manager.enable("org.wiremann.example.logger"));
    disable_fail_manager.shutdown();
    assert!(read_log(&disable_fail_log).ends_with("shutdown\n"));

    let rapid_toggle_root = temp.path().join("rapid-toggle");
    let rapid_toggle_log = temp.path().join("rapid-toggle.log");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&rapid_toggle_root),
    );
    set_plugin_environment("slow-enable", &rapid_toggle_log);
    let rapid_toggle_manager = PluginManager::load_from_root(&rapid_toggle_root);
    wait_for(|| {
        rapid_toggle_manager
            .plugins()
            .iter()
            .any(|plugin| plugin.state == PluginRuntimeState::Enabling)
    });
    assert!(rapid_toggle_manager.disable("org.wiremann.example.logger"));
    assert!(rapid_toggle_manager.enable("org.wiremann.example.logger"));
    wait_for(|| rapid_toggle_manager.is_active("org.wiremann.example.logger"));
    let rapid_toggle_contents = read_log(&rapid_toggle_log);
    assert!(rapid_toggle_contents.contains("enabled:2\n"));
    assert!(rapid_toggle_contents.contains("disabled\n"));
    rapid_toggle_manager.shutdown();

    let panic_root = temp.path().join("init-panic");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&panic_root),
    );
    set_plugin_environment("initialize-panic", &temp.path().join("init-panic.log"));
    let panic_manager = PluginManager::load_from_root(&panic_root);
    wait_for(|| {
        panic_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("initialization panicked"))
    });
    panic_manager.shutdown();

    let event_panic_root = temp.path().join("event-panic");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&event_panic_root),
    );
    let event_panic_log = temp.path().join("event-panic.log");
    set_plugin_environment("event-panic", &event_panic_log);
    let event_panic_manager = PluginManager::load_from_root(&event_panic_root);
    wait_for(|| event_panic_manager.is_active("org.wiremann.example.logger"));
    assert!(
        event_panic_manager
            .publisher()
            .publish(PluginEvent::TrackChanged {
                track: TrackKey([1; 16]),
            })
    );
    wait_for(|| {
        event_panic_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("event callback panicked"))
    });
    event_panic_manager.shutdown();

    let stuck_root = temp.path().join("stuck-callback");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&stuck_root),
    );
    let stuck_log = temp.path().join("stuck.log");
    set_plugin_environment("stuck-event", &stuck_log);
    let stuck_manager = PluginManager::load_from_root(&stuck_root);
    wait_for(|| stuck_manager.is_active("org.wiremann.example.logger"));
    assert!(
        stuck_manager
            .publisher()
            .publish(PluginEvent::TrackChanged {
                track: TrackKey([9; 16]),
            })
    );
    wait_for(|| read_log(&stuck_log).contains("blocking in event callback"));
    let started = Instant::now();
    stuck_manager.shutdown();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        stuck_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("shutdown deadline exceeded"))
    );

    let stuck_disable_root = temp.path().join("stuck-disable");
    let stuck_disable_log = temp.path().join("stuck-disable.log");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&stuck_disable_root),
    );
    set_plugin_environment("stuck-disable", &stuck_disable_log);
    let stuck_disable_manager = PluginManager::load_from_root(&stuck_disable_root);
    wait_for(|| stuck_disable_manager.is_active("org.wiremann.example.logger"));
    assert!(stuck_disable_manager.disable("org.wiremann.example.logger"));
    wait_for(|| read_log(&stuck_disable_log).contains("blocking in disable"));
    let started = Instant::now();
    stuck_disable_manager.shutdown();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        stuck_disable_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("shutdown deadline exceeded"))
    );

    let stuck_shutdown_root = temp.path().join("stuck-shutdown");
    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package(&stuck_shutdown_root),
    );
    set_plugin_environment("stuck-shutdown", &temp.path().join("stuck-shutdown.log"));
    let stuck_shutdown_manager = PluginManager::load_from_root(&stuck_shutdown_root);
    wait_for(|| stuck_shutdown_manager.is_active("org.wiremann.example.logger"));
    let started = Instant::now();
    stuck_shutdown_manager.shutdown();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        stuck_shutdown_manager
            .failures()
            .iter()
            .any(|failure| failure.message.contains("shutdown deadline exceeded"))
    );
}

struct PluginViewHost(Option<gpui::AnyView>);

impl gpui::Render for PluginViewHost {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let mut root = gpui::div();
        if let Some(view) = &self.0 {
            root = root.child(view.clone());
        }
        root
    }
}

#[gpui::test]
fn independently_built_plugin_view_renders_and_invalidates(cx: &mut gpui::TestAppContext) {
    let _env_lock = TEST_ENV_LOCK.lock().unwrap();
    let temp = TestDir::new();
    let target_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/plugin-test-build");
    let plugin_root = temp.path().join("plugins");
    let package_dir = package(&plugin_root);
    let log_path = temp.path().join("view.log");

    build_fixture(
        &target_dir,
        None,
        "org.wiremann.example.logger",
        &package_dir,
    );
    set_plugin_environment("", &log_path);
    let manager = PluginManager::load_from_root(&plugin_root);
    wait_for(|| manager.is_active("org.wiremann.example.logger"));
    let initial_context = ui_context(gpui::rgb(0x3b82f6));
    let view = cx.update(|app| {
        manager
            .create_plugin_view_with_context("org.wiremann.example.logger", app, initial_context)
            .unwrap()
            .expect("fixture provides a view")
    });

    let (root, visual) = cx.add_window_view(|_, _| PluginViewHost(Some(view)));
    visual.run_until_parked();
    let bounds = visual
        .debug_bounds("plugin_button_increment")
        .expect("plugin button rendered in the host window");
    visual.simulate_click(
        gpui::Point {
            x: bounds.origin.x + bounds.size.width / 2.0,
            y: bounds.origin.y + bounds.size.height / 2.0,
        },
        gpui::Modifiers::none(),
    );
    visual.run_until_parked();
    wait_for(|| read_log(&log_path).contains("view rendered clicks: 1"));
    let changed_context = ui_context(gpui::rgb(0xef4444));
    visual.update(|_, app| manager.notify_ui_context_changed(app, changed_context));
    visual.run_until_parked();
    wait_for(|| read_log(&log_path).contains("theme changed: 1"));
    wait_for(|| read_log(&log_path).contains("view rendered clicks: 1"));
    assert!(manager.disable_plugin("org.wiremann.example.logger"));
    wait_for(|| !manager.is_active("org.wiremann.example.logger"));
    visual.update(|_, app| manager.notify_ui_context_changed(app, initial_context));
    assert!(visual.update(|_, app| {
        manager
            .create_plugin_view_with_context("org.wiremann.example.logger", app, initial_context)
            .is_err()
    }));
    root.update(visual, |host, cx| {
        host.0 = None;
        cx.notify();
    });
    visual.run_until_parked();
    assert!(!read_log(&log_path).contains("theme changed: 2"));
    manager.shutdown();
    assert_eq!(
        manager.plugin_abi_after_shutdown("org.wiremann.example.logger"),
        Some(wiremann_plugin_api::PluginAbiInfo::current())
    );
}
