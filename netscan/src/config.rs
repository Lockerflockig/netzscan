//! Einstellungen aus `~/.config/netscan/config.toml` (optional).
//!
//! ```toml
//! [filters]
//! pis = "vendor:raspberry"
//! drucker = "name:*drucker* -is:offline"
//! ```
//!
//! Gespeicherte Filter ruft man mit `@name` auf: `netscan find @pis`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::filter::UsageError;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
}

pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("netscan/config.toml"))
}

/// Lädt die Einstellungen. Keine Datei → Standardwerte; kaputte Datei → Fehler mit Pfad.
pub fn load() -> Result<Config> {
    let Some(p) = path() else { return Ok(Config::default()) };
    match std::fs::read_to_string(&p) {
        Ok(text) => toml::from_str(&text).with_context(|| format!("{} is invalid", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", p.display())),
    }
}

/// Ersetzt `@name` durch den gespeicherten Filter.
pub fn expand(args: &[String], cfg: &Config) -> Result<Vec<String>, UsageError> {
    args.iter()
        .map(|a| match a.strip_prefix('@') {
            Some(name) => cfg.filters.get(name).cloned().ok_or_else(|| {
                let known: Vec<&str> = cfg.filters.keys().map(String::as_str).collect();
                UsageError(if known.is_empty() {
                    format!("no saved filter '@{name}' – define filters in [filters] of {}", shown_path())
                } else {
                    format!("no saved filter '@{name}' – saved: {}", known.join(", "))
                })
            }),
            None => Ok(a.clone()),
        })
        .collect()
}

fn shown_path() -> String {
    path().map(|p| p.display().to_string()).unwrap_or_else(|| "~/.config/netscan/config.toml".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_filters() {
        let cfg: Config = toml::from_str("[filters]\npis = \"vendor:raspberry\"\n").unwrap();
        let out = expand(&["@pis".into(), "-is:offline".into()], &cfg).unwrap();
        assert_eq!(out, ["vendor:raspberry", "-is:offline"]);
        assert!(expand(&["@nix".into()], &cfg).unwrap_err().0.contains("pis"));
        assert!(toml::from_str::<Config>("[unbekannt]\nx = 1\n").is_err());
    }
}
