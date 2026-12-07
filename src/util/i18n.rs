//! Internationalization (i18n) runtime backed by Mozilla Fluent (`fluent-bundle`).
//!
//! Embeds domain-split `.ftl` catalogs from `locales/<lang>/` at compile time,
//! resolves the active locale from `--locale` > `RUN_LOCALE` > `Run.toml`
//! `[core].locale` > OS `LC_ALL`/`LC_MESSAGES`/`LANG` > `en` fallback, and exposes
//! [`t`] and [`tf`] lookup helpers with Unicode bidi isolation disabled for clean
//! terminal and JSON output.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
pub use fluent_bundle::FluentValue;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::util::output::Printer;

/// Default fallback locale identifier.
pub const DEFAULT_LOCALE: &str = "en";

/// Supported built-in locale tags compiled into the binary.
pub const SUPPORTED_LOCALES: &[&str] = &["en"];

/// Embedded English CLI messages catalog.
const EN_CLI_FTL: &str = include_str!("../../locales/en/cli.ftl");
/// Embedded English core runner messages catalog.
const EN_CORE_FTL: &str = include_str!("../../locales/en/core.ftl");
/// Embedded English TUI messages catalog.
const EN_TUI_FTL: &str = include_str!("../../locales/en/tui.ftl");
/// Embedded English error/config/security messages catalog.
const EN_ERRORS_FTL: &str = include_str!("../../locales/en/errors.ftl");

/// Outcome of resolving the active locale across CLI, env, config, and OS sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleResolution {
    /// Active supported locale code selected for formatting (always in [`SUPPORTED_LOCALES`]).
    pub active: String,
    /// Original unsupported locale value if provided via explicit `--locale`,
    /// `RUN_LOCALE`, or `Run.toml` `[core].locale` (never set for OS `LANG`).
    pub unsupported_explicit: Option<String>,
}

/// Global active Fluent bundle (lazily initialized to `en`).
static ACTIVE_BUNDLE: OnceLock<RwLock<Arc<FluentBundle<FluentResource>>>> = OnceLock::new();

/// Ensures an unsupported explicit locale warning is emitted at most once per process.
static WARNED_UNSUPPORTED: AtomicBool = AtomicBool::new(false);

/// Embedded `.ftl` catalog slices for a supported locale tag.
fn catalog_sources(locale: &str) -> Option<&'static [&'static str]> {
    match locale {
        "en" => Some(&[EN_CLI_FTL, EN_CORE_FTL, EN_TUI_FTL, EN_ERRORS_FTL]),
        _ => None,
    }
}

/// Normalize a locale tag (e.g. `en_US.UTF-8` -> `en-US`, `th_TH@latin` -> `th-TH`).
pub fn normalize_locale(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_codeset = trimmed.split('.').next().unwrap_or(trimmed);
    let without_modifier = without_codeset.split('@').next().unwrap_or(without_codeset);
    without_modifier.replace('_', "-")
}

/// Match a normalized locale tag against [`SUPPORTED_LOCALES`] (exact, then primary subtag).
fn match_supported(normalized: &str) -> Option<&'static str> {
    if normalized.is_empty() {
        return None;
    }
    let lower = normalized.to_ascii_lowercase();
    if let Some(&exact) = SUPPORTED_LOCALES
        .iter()
        .find(|&&sup| sup.eq_ignore_ascii_case(&lower))
    {
        return Some(exact);
    }
    let primary = lower.split('-').next().unwrap_or("");
    SUPPORTED_LOCALES
        .iter()
        .copied()
        .find(|&sup| sup.eq_ignore_ascii_case(primary))
}

/// Resolve the active locale from CLI, env, config, and OS values.
///
/// Precedence:
/// 1. `cli_locale` (`--locale`)
/// 2. `run_locale_env` (`RUN_LOCALE`)
/// 3. `config_locale` (`Run.toml [core].locale`)
/// 4. `os_locale_env` (`LC_ALL` / `LC_MESSAGES` / `LANG`)
/// 5. [`DEFAULT_LOCALE`] (`"en"`)
///
/// Unsupported explicit overrides set [`LocaleResolution::unsupported_explicit`] and
/// fall back to [`DEFAULT_LOCALE`]; unsupported OS locale values fall back silently.
pub fn resolve_locale(
    cli_locale: Option<&str>,
    run_locale_env: Option<&str>,
    config_locale: Option<&str>,
    os_locale_env: Option<&str>,
) -> LocaleResolution {
    let explicit_candidates = [cli_locale, run_locale_env, config_locale];
    for candidate in explicit_candidates.into_iter().flatten() {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm = normalize_locale(trimmed);
        if let Some(matched) = match_supported(&norm) {
            return LocaleResolution {
                active: matched.to_string(),
                unsupported_explicit: None,
            };
        }
        return LocaleResolution {
            active: DEFAULT_LOCALE.to_string(),
            unsupported_explicit: Some(trimmed.to_string()),
        };
    }

    if let Some(os_val) = os_locale_env {
        let trimmed = os_val.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("c")
            && !trimmed.eq_ignore_ascii_case("posix")
        {
            let norm = normalize_locale(trimmed);
            if let Some(matched) = match_supported(&norm) {
                return LocaleResolution {
                    active: matched.to_string(),
                    unsupported_explicit: None,
                };
            }
        }
    }

    LocaleResolution {
        active: DEFAULT_LOCALE.to_string(),
        unsupported_explicit: None,
    }
}

/// Parse embedded `.ftl` sources for `locale` into a concurrent [`FluentBundle`].
fn build_bundle(locale: &str) -> FluentBundle<FluentResource> {
    let resolved = if catalog_sources(locale).is_some() {
        locale
    } else {
        DEFAULT_LOCALE
    };
    let langid: LanguageIdentifier = resolved
        .parse()
        .unwrap_or_else(|_| DEFAULT_LOCALE.parse().expect("valid default locale"));
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // Disable Unicode bidi isolation characters so terminal/JSON assertions stay exact.
    bundle.set_use_isolating(false);

    if let Some(sources) = catalog_sources(resolved) {
        for src in sources {
            let resource = match FluentResource::try_new((*src).to_string()) {
                Ok(res) => res,
                Err((partial, _errs)) => partial,
            };
            bundle.add_resource_overriding(resource);
        }
    }
    bundle
}

/// Access the lazily initialized global bundle lock.
fn bundle_lock() -> &'static RwLock<Arc<FluentBundle<FluentResource>>> {
    ACTIVE_BUNDLE.get_or_init(|| RwLock::new(Arc::new(build_bundle(DEFAULT_LOCALE))))
}

/// Read the OS locale environment (`LC_ALL` > `LC_MESSAGES` > `LANG`).
fn read_os_locale_env() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
        {
            return Some(val);
        }
    }
    None
}

/// Initialize or update the global active Fluent bundle from `--locale` and `Run.toml` `[core].locale`.
pub fn init(cli_locale: Option<&str>, config_locale: Option<&str>) -> LocaleResolution {
    let run_locale_env = std::env::var("RUN_LOCALE").ok();
    let os_locale_env = read_os_locale_env();
    let resolution = resolve_locale(
        cli_locale,
        run_locale_env.as_deref(),
        config_locale,
        os_locale_env.as_deref(),
    );

    let bundle = Arc::new(build_bundle(&resolution.active));
    if let Ok(mut guard) = bundle_lock().write() {
        *guard = bundle;
    }
    resolution
}

/// Emit a warning if an explicit locale was unsupported (suppressed in `--json` mode, at most once).
pub fn warn_if_unsupported(resolution: &LocaleResolution, printer: Printer, json_mode: bool) {
    if !json_mode
        && let Some(ref locale) = resolution.unsupported_explicit
        && !WARNED_UNSUPPORTED.swap(true, Ordering::Relaxed)
    {
        printer.warning(&tf(
            "cli-unsupported-locale",
            &[("locale", FluentValue::from(locale.as_str()))],
        ));
    }
}

/// Re-resolve locale once `Run.toml` is loaded when `[core].locale` is configured.
pub fn apply_config_locale(
    cli_locale: Option<&str>,
    config_locale: Option<&str>,
    printer: Printer,
    json_mode: bool,
) {
    if config_locale.is_none() {
        return;
    }
    let resolution = init(cli_locale, config_locale);
    warn_if_unsupported(&resolution, printer, json_mode);
}

/// Look up and format a Fluent message `id` with optional arguments.
fn format_with_args(id: &str, args: Option<&FluentArgs<'_>>) -> String {
    let bundle = bundle_lock()
        .read()
        .map(|g| Arc::clone(&g))
        .unwrap_or_else(|_| Arc::new(build_bundle(DEFAULT_LOCALE)));
    let Some(msg) = bundle.get_message(id) else {
        return id.to_string();
    };
    let Some(pattern) = msg.value() else {
        return id.to_string();
    };
    let mut errors = Vec::new();
    bundle
        .format_pattern(pattern, args, &mut errors)
        .into_owned()
}

/// Translate message `id` without arguments using the active locale bundle.
pub fn t(id: &str) -> String {
    format_with_args(id, None)
}

/// Translate message `id` with named Fluent arguments using the active locale bundle.
pub fn tf<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> String {
    if args.is_empty() {
        return format_with_args(id, None);
    }
    let mut fluent_args = FluentArgs::with_capacity(args.len());
    for (name, val) in args {
        fluent_args.set(*name, val.clone());
    }
    format_with_args(id, Some(&fluent_args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_english_catalog_parses_cleanly_without_isolating_marks() {
        for (name, src) in [
            ("cli.ftl", EN_CLI_FTL),
            ("core.ftl", EN_CORE_FTL),
            ("tui.ftl", EN_TUI_FTL),
            ("errors.ftl", EN_ERRORS_FTL),
        ] {
            let parsed = FluentResource::try_new((*src).to_string());
            assert!(
                parsed.is_ok(),
                "English catalog '{name}' failed to parse cleanly: {:?}",
                parsed.err().map(|(_, errs)| errs)
            );
        }

        let formatted = tf("cli-dir-missing", &[("dir", FluentValue::from("/tmp/x"))]);
        assert_eq!(formatted, "Specified directory does not exist: /tmp/x");
        assert!(!formatted.contains('\u{2068}'));
        assert!(!formatted.contains('\u{2069}'));
    }

    #[test]
    fn test_locale_resolution_precedence_and_fallback() {
        // Explicit CLI wins over RUN_LOCALE, config, and OS.
        let r1 = resolve_locale(Some("en-US"), Some("fr"), Some("de"), Some("th_TH.UTF-8"));
        assert_eq!(
            r1,
            LocaleResolution {
                active: "en".to_string(),
                unsupported_explicit: None,
            }
        );

        // Explicit unsupported CLI warns & falls back to `en`.
        let r2 = resolve_locale(Some("zz"), Some("en"), None, None);
        assert_eq!(
            r2,
            LocaleResolution {
                active: "en".to_string(),
                unsupported_explicit: Some("zz".to_string()),
            }
        );

        // RUN_LOCALE overrides Run.toml; unsupported warns & falls back.
        let r3 = resolve_locale(None, Some("th"), Some("en"), None);
        assert_eq!(
            r3,
            LocaleResolution {
                active: "en".to_string(),
                unsupported_explicit: Some("th".to_string()),
            }
        );

        // Unsupported Run.toml [core].locale warns & falls back.
        let r4 = resolve_locale(None, None, Some("ja"), Some("en_US.UTF-8"));
        assert_eq!(
            r4,
            LocaleResolution {
                active: "en".to_string(),
                unsupported_explicit: Some("ja".to_string()),
            }
        );

        // Unsupported OS LANG falls back silently to `en`.
        let r5 = resolve_locale(None, None, None, Some("th_TH.UTF-8"));
        assert_eq!(
            r5,
            LocaleResolution {
                active: "en".to_string(),
                unsupported_explicit: None,
            }
        );
    }
}
