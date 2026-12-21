//! Application settings model (SPEC §8) and the pure logic around it.
//!
//! Persistence lives in [`crate::storage`]; the async [`SettingsService`] ties both together.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::error::AppError;
use crate::storage::{settings_repo, Database, StorageError};

/// Current schema version of [`Settings`].
pub const SETTINGS_VERSION: u32 = 1;

/// Accepted context lengths bounds for the engine.
const MIN_CONTEXT: u32 = 512;
const MAX_CONTEXT: u32 = 1_048_576;
/// Upper bound for an explicit thread count.
const MAX_THREADS: u32 = 1024;

/// Light/dark preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Theme {
    /// Follow macOS.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// Accent color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AccentColor {
    /// Blue (default).
    #[default]
    Blue,
    /// Purple.
    Purple,
    /// Pink.
    Pink,
    /// Orange.
    Orange,
    /// Green.
    Green,
    /// Graphite.
    Graphite,
}

/// UI density.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Density {
    /// Default spacing.
    #[default]
    Comfortable,
    /// Tighter spacing.
    Compact,
}

/// Tri-state used by "Reduce motion".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ReduceMotion {
    /// Follow macOS.
    #[default]
    System,
    /// Always reduce.
    On,
    /// Never reduce.
    Off,
}

/// Root text size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TextSize {
    /// Small.
    S,
    /// Medium (default).
    #[default]
    M,
    /// Large.
    L,
    /// Extra large.
    Xl,
}

/// Preset applied to new chats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DefaultPreset {
    /// Precise.
    Precise,
    /// Balanced (default).
    #[default]
    Balanced,
    /// Creative.
    Creative,
}

/// Which model a new chat starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum NewChatModel {
    /// The last used model.
    #[default]
    LastUsed,
    /// The default model.
    Default,
}

/// Flash attention mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum FlashAttentionSetting {
    /// Let llama.cpp decide.
    #[default]
    Auto,
    /// Force on.
    On,
    /// Force off.
    Off,
}

/// General settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct GeneralSettings {
    /// Default model id.
    pub default_model_id: Option<String>,
    /// Default preset.
    pub default_preset: DefaultPreset,
    /// Model used by new chats.
    pub new_chat_model: NewChatModel,
    /// Start Nido at login.
    pub launch_at_login: bool,
    /// Keep generating when the user leaves a chat.
    pub continue_generation_in_background: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            default_model_id: None,
            default_preset: DefaultPreset::Balanced,
            new_chat_model: NewChatModel::LastUsed,
            launch_at_login: false,
            continue_generation_in_background: true,
        }
    }
}

/// Appearance settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct AppearanceSettings {
    /// Theme.
    pub theme: Theme,
    /// Accent color.
    pub accent_color: AccentColor,
    /// Density.
    pub density: Density,
}

/// Accessibility settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct AccessibilitySettings {
    /// Reduce motion.
    pub reduce_motion: ReduceMotion,
    /// Increase contrast.
    pub increase_contrast: bool,
    /// Text size.
    pub text_size: TextSize,
    /// Always show the focus ring.
    pub always_show_focus_ring: bool,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            reduce_motion: ReduceMotion::System,
            increase_contrast: false,
            text_size: TextSize::M,
            always_show_focus_ring: false,
        }
    }
}

/// Models storage settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct ModelsSettings {
    /// Directory holding downloaded models.
    pub directory: String,
}

/// Inference engine settings (applied from M5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct EngineSettings {
    /// Context length.
    pub context_length: u32,
    /// GPU layers (`"all"` or a count).
    pub gpu_layers: GpuLayersSetting,
    /// Flash attention.
    pub flash_attention: FlashAttentionSetting,
    /// Threads (`"auto"` or a count).
    pub threads: ThreadsSetting,
    /// Batch size.
    pub batch_size: Option<u32>,
    /// Context length used for estimates.
    pub estimate_context_length: u32,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            context_length: 8192,
            gpu_layers: GpuLayersSetting::default(),
            flash_attention: FlashAttentionSetting::Auto,
            threads: ThreadsSetting::default(),
            batch_size: None,
            estimate_context_length: 8192,
        }
    }
}

/// GPU layer preference: automatic, all layers, or an explicit count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, TS)]
#[ts(export, type = "\"auto\" | \"all\" | number")]
pub enum GpuLayersSetting {
    /// Estimate the offload automatically.
    #[default]
    Auto,
    /// Offload everything.
    All,
    /// Offload this many layers.
    Count(u32),
}

/// `"auto"` or a number of threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, TS)]
#[ts(export, type = "\"auto\" | number")]
pub enum ThreadsSetting {
    /// Use performance cores.
    #[default]
    Auto,
    /// Explicit count.
    Count(u32),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NamedOrCount {
    Name(String),
    Count(u32),
}

macro_rules! named_or_count {
    ($ty:ident, $named:ident, $lit:literal) => {
        impl Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                match self {
                    Self::$named => s.serialize_str($lit),
                    Self::Count(n) => s.serialize_u32(*n),
                }
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                match NamedOrCount::deserialize(d)? {
                    NamedOrCount::Name(n) if n == $lit => Ok(Self::$named),
                    NamedOrCount::Name(n) => Err(serde::de::Error::custom(format!(
                        "expected \"{}\" or a number, got \"{n}\"",
                        $lit
                    ))),
                    NamedOrCount::Count(n) => Ok(Self::Count(n)),
                }
            }
        }
    };
}
impl From<GpuLayersSetting> for crate::options::GpuLayers {
    fn from(setting: GpuLayersSetting) -> Self {
        match setting {
            GpuLayersSetting::Auto => Self::Auto,
            GpuLayersSetting::All => Self::All,
            GpuLayersSetting::Count(n) => Self::Count(n),
        }
    }
}

impl From<crate::options::GpuLayers> for GpuLayersSetting {
    fn from(layers: crate::options::GpuLayers) -> Self {
        match layers {
            crate::options::GpuLayers::Auto => Self::Auto,
            crate::options::GpuLayers::All => Self::All,
            crate::options::GpuLayers::Count(n) => Self::Count(n),
        }
    }
}
impl Serialize for GpuLayersSetting {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::options::GpuLayers::from(*self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GpuLayersSetting {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        crate::options::GpuLayers::deserialize(deserializer).map(Self::from)
    }
}

named_or_count!(ThreadsSetting, Auto, "auto");

/// Download settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct DownloadSettings {
    /// Concurrent downloads (1-3).
    pub concurrent: u8,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self { concurrent: 1 }
    }
}

/// UI state worth persisting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct UiSettings {
    /// Sidebar collapsed.
    pub sidebar_collapsed: bool,
    /// Last visited settings section.
    pub last_settings_section: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            last_settings_section: "general".to_string(),
        }
    }
}

/// All persisted settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, rename_all = "camelCase")]
pub struct Settings {
    /// Schema version.
    pub version: u32,
    /// General.
    pub general: GeneralSettings,
    /// Appearance.
    pub appearance: AppearanceSettings,
    /// Accessibility.
    pub accessibility: AccessibilitySettings,
    /// Models storage.
    pub models: ModelsSettings,
    /// Engine.
    pub engine: EngineSettings,
    /// Downloads.
    pub downloads: DownloadSettings,
    /// UI state.
    pub ui: UiSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            accessibility: AccessibilitySettings::default(),
            models: ModelsSettings::default(),
            engine: EngineSettings::default(),
            downloads: DownloadSettings::default(),
            ui: UiSettings::default(),
        }
    }
}

impl Settings {
    /// Defaults with the models directory set to `<app_data_dir>/models`.
    pub fn defaults_for(app_data_dir: &Path) -> Self {
        let mut s = Self::default();
        s.models.directory = app_data_dir.join("models").to_string_lossy().into_owned();
        s
    }

    /// Validates a stored JSON value: unknown keys are dropped, invalid or missing sections fall
    /// back to defaults (SPEC §8).
    pub fn from_stored(value: &Value, defaults: &Settings) -> Settings {
        fn section<T: serde::de::DeserializeOwned>(v: &Value, key: &str, default: T) -> T {
            v.get(key)
                .and_then(|s| serde_json::from_value(s.clone()).ok())
                .unwrap_or(default)
        }
        let mut s = Settings {
            version: SETTINGS_VERSION,
            general: section(value, "general", defaults.general.clone()),
            appearance: section(value, "appearance", defaults.appearance.clone()),
            accessibility: section(value, "accessibility", defaults.accessibility.clone()),
            models: section(value, "models", defaults.models.clone()),
            engine: section(value, "engine", defaults.engine.clone()),
            downloads: section(value, "downloads", defaults.downloads.clone()),
            ui: section(value, "ui", defaults.ui.clone()),
        };
        s.sanitize(defaults);
        s
    }

    /// Clamps numeric values and fills empty paths.
    pub fn sanitize(&mut self, defaults: &Settings) {
        self.downloads.concurrent = self.downloads.concurrent.clamp(1, 3);
        self.engine.context_length = self.engine.context_length.clamp(MIN_CONTEXT, MAX_CONTEXT);
        self.engine.estimate_context_length = self
            .engine
            .estimate_context_length
            .clamp(MIN_CONTEXT, MAX_CONTEXT);
        if let ThreadsSetting::Count(n) = &mut self.engine.threads {
            *n = (*n).clamp(1, MAX_THREADS);
        }
        // A zero batch size is meaningless: fall back to the engine default.
        if self.engine.batch_size == Some(0) {
            self.engine.batch_size = None;
        }
        // A relative folder would resolve against whatever the working directory is.
        if self.models.directory.trim().is_empty()
            || self.models.directory.contains('\0')
            || !Path::new(&self.models.directory).is_absolute()
        {
            self.models.directory = defaults.models.directory.clone();
        }
        if self.ui.last_settings_section.trim().is_empty() {
            self.ui.last_settings_section = defaults.ui.last_settings_section.clone();
        }
        self.version = SETTINGS_VERSION;
    }

    /// Applies a partial JSON patch (deep merge; `null` clears optional values) and validates it.
    pub fn apply_patch(
        &self,
        patch: &Value,
        defaults: &Settings,
    ) -> Result<Settings, StorageError> {
        if !patch.is_object() {
            return Err(StorageError::Invalid(
                "settings patch must be an object".into(),
            ));
        }
        let mut merged = serde_json::to_value(self)?;
        merge(&mut merged, patch);
        let mut next: Settings = serde_json::from_value(merged)
            .map_err(|e| StorageError::Invalid(format!("invalid settings patch: {e}")))?;
        next.sanitize(defaults);
        Ok(next)
    }
}

fn merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                match t.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => merge(existing, v),
                    _ => {
                        t.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (t, p) => *t = p.clone(),
    }
}

/// Async facade over the settings repository.
pub struct SettingsService {
    db: Arc<Database>,
    defaults: Settings,
}

impl SettingsService {
    /// Creates a service; `app_data_dir` determines the default models directory.
    pub fn new(db: Arc<Database>, app_data_dir: &Path) -> Self {
        Self {
            db,
            defaults: Settings::defaults_for(app_data_dir),
        }
    }

    /// Default models directory.
    pub fn default_models_dir(&self) -> PathBuf {
        PathBuf::from(&self.defaults.models.directory)
    }

    /// Loads the settings, falling back to defaults.
    pub async fn get(&self) -> Result<Settings, AppError> {
        let db = Arc::clone(&self.db);
        let defaults = self.defaults.clone();
        run_blocking(move || settings_repo::load(&db, &defaults)).await
    }

    /// Applies a patch and persists the result.
    pub async fn update(&self, patch: Value) -> Result<Settings, AppError> {
        let db = Arc::clone(&self.db);
        let defaults = self.defaults.clone();
        run_blocking(move || {
            let current = settings_repo::load(&db, &defaults)?;
            let next = current.apply_patch(&patch, &defaults)?;
            settings_repo::save(&db, &next)?;
            Ok(next)
        })
        .await
    }
}

async fn run_blocking<T, F>(f: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, StorageError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| {
            AppError::new(crate::error::ErrorCode::Unknown, "Background task failed")
                .with_details(e.to_string())
        })?
        .map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn defaults() -> Settings {
        Settings::defaults_for(Path::new("/data"))
    }

    #[test]
    fn engine_gpu_layers_preserve_auto_and_stored_all() {
        for (stored, expected) in [
            ("auto", GpuLayersSetting::Auto),
            ("all", GpuLayersSetting::All),
        ] {
            let engine: EngineSettings =
                serde_json::from_value(json!({ "gpuLayers": stored })).unwrap();
            assert_eq!(engine.gpu_layers, expected);
            assert_eq!(serde_json::to_value(engine).unwrap()["gpuLayers"], stored);
        }
    }

    #[test]
    fn defaults_match_spec() {
        let d = defaults();
        assert_eq!(d.version, 1);
        assert_eq!(Path::new(&d.models.directory), Path::new("/data/models"));
        assert_eq!(d.engine.context_length, 8192);
        assert_eq!(d.engine.gpu_layers, GpuLayersSetting::Auto);
        assert_eq!(d.engine.threads, ThreadsSetting::Auto);
        assert_eq!(d.downloads.concurrent, 1);
    }

    #[test]
    fn serializes_to_spec_shape() {
        let v = serde_json::to_value(defaults()).unwrap();
        assert_eq!(v["appearance"]["accentColor"], "blue");
        assert_eq!(v["accessibility"]["textSize"], "m");
        assert_eq!(v["accessibility"]["reduceMotion"], "system");
        assert_eq!(v["general"]["newChatModel"], "lastUsed");
        assert_eq!(v["engine"]["gpuLayers"], "auto");
        assert_eq!(v["engine"]["threads"], "auto");
        assert_eq!(v["engine"]["batchSize"], Value::Null);
    }

    #[test]
    fn background_generation_defaults_on_and_retains_an_explicit_opt_out() {
        let defaults = defaults();
        let legacy = json!({"general": {"launchAtLogin": true}});
        let settings = Settings::from_stored(&legacy, &defaults);
        assert!(settings.general.continue_generation_in_background);
        let disabled = settings
            .apply_patch(
                &json!({"general": {"continueGenerationInBackground": false}}),
                &defaults,
            )
            .unwrap();
        let saved = serde_json::to_value(disabled).unwrap();
        let restored = Settings::from_stored(&saved, &defaults);
        assert!(!restored.general.continue_generation_in_background);
        assert!(restored.general.launch_at_login);
    }

    #[test]
    fn sanitize_rejects_degenerate_engine_and_folder_values() {
        let d = defaults();
        let s = d
            .apply_patch(
                &json!({"engine": {"threads": 0, "batchSize": 0}, "models": {"directory": "relative/dir"}}),
                &d,
            )
            .unwrap();
        assert_eq!(s.engine.threads, ThreadsSetting::Count(1));
        assert_eq!(s.engine.batch_size, None);
        assert_eq!(s.models.directory, d.models.directory);
        let s = d
            .apply_patch(&json!({"engine": {"threads": 999999}}), &d)
            .unwrap();
        assert_eq!(s.engine.threads, ThreadsSetting::Count(MAX_THREADS));
    }

    #[test]
    fn counts_roundtrip() {
        let s = defaults()
            .apply_patch(
                &json!({"engine": {"gpuLayers": 20, "threads": 6}}),
                &defaults(),
            )
            .unwrap();
        assert_eq!(s.engine.gpu_layers, GpuLayersSetting::Count(20));
        assert_eq!(s.engine.threads, ThreadsSetting::Count(6));
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["engine"]["gpuLayers"], 20);
    }

    #[test]
    fn patch_merges_deeply() {
        let s = defaults()
            .apply_patch(&json!({"appearance": {"theme": "dark"}}), &defaults())
            .unwrap();
        assert_eq!(s.appearance.theme, Theme::Dark);
        assert_eq!(s.appearance.accent_color, AccentColor::Blue);
    }

    #[test]
    fn patch_rejects_invalid_values() {
        let err = defaults()
            .apply_patch(&json!({"appearance": {"theme": "neon"}}), &defaults())
            .unwrap_err();
        assert!(matches!(err, StorageError::Invalid(_)));
        assert!(defaults().apply_patch(&json!(3), &defaults()).is_err());
    }

    #[test]
    fn patch_clamps_values() {
        let s = defaults()
            .apply_patch(&json!({"downloads": {"concurrent": 9}}), &defaults())
            .unwrap();
        assert_eq!(s.downloads.concurrent, 3);
    }

    #[test]
    fn null_clears_optional_values() {
        let s = defaults()
            .apply_patch(&json!({"general": {"defaultModelId": "a:b"}}), &defaults())
            .unwrap();
        assert_eq!(s.general.default_model_id.as_deref(), Some("a:b"));
        let s = s
            .apply_patch(&json!({"general": {"defaultModelId": null}}), &defaults())
            .unwrap();
        assert_eq!(s.general.default_model_id, None);
    }

    #[test]
    fn stored_values_are_validated() {
        let stored = json!({
            "version": 99,
            "unknownRoot": 1,
            "appearance": {"theme": "dark", "extra": true},
            "accessibility": {"textSize": "gigantic"},
            "downloads": {"concurrent": 0}
        });
        let s = Settings::from_stored(&stored, &defaults());
        assert_eq!(s.version, 1);
        assert_eq!(s.appearance.theme, Theme::Dark);
        // Invalid section falls back to defaults.
        assert_eq!(s.accessibility, AccessibilitySettings::default());
        // Out of range clamped; missing sections defaulted.
        assert_eq!(s.downloads.concurrent, 1);
        assert_eq!(Path::new(&s.models.directory), Path::new("/data/models"));
    }
}
