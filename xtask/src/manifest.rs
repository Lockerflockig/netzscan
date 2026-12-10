//! Installationsprotokoll: was `install` angelegt hat, damit `uninstall` genau das entfernt
//! und ein erneutes `install` den letzten Ordner vorschlägt.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::sys::Ctx;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub prefix: PathBuf,
    pub bin: PathBuf,
    pub probe: PathBuf,
    #[serde(default)]
    pub desktop: Option<PathBuf>,
    /// Die Desktop-App (`cargo xtask install --gui`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gui_bin: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gui_desktop: Option<PathBuf>,
    /// Dateien, die root gehören (Entfernen per sudo/doas).
    #[serde(default)]
    pub root_files: Vec<PathBuf>,
    /// Dateien des Benutzers.
    #[serde(default)]
    pub user_files: Vec<PathBuf>,
    /// Ordner, die als root neu angelegt wurden (werden entfernt, wenn leer).
    #[serde(default)]
    pub root_dirs: Vec<PathBuf>,
    /// Die Gruppe `netscan` wurde vom Installer angelegt.
    #[serde(default)]
    pub group_created: bool,
}

impl Manifest {
    pub fn path(ctx: &Ctx) -> PathBuf {
        ctx.state_dir().join("install.json")
    }

    pub fn load(ctx: &Ctx) -> Option<Manifest> {
        serde_json::from_slice(&fs::read(Manifest::path(ctx)).ok()?).ok()
    }

    pub fn save(&self, ctx: &Ctx) -> Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        ctx.write_user_file(&Manifest::path(ctx), &data, 0o644).context("cannot save install.json")
    }

    pub fn add_root_file(&mut self, p: PathBuf) {
        if !self.root_files.contains(&p) {
            self.root_files.push(p);
        }
    }

    pub fn add_user_file(&mut self, p: PathBuf) {
        if !self.user_files.contains(&p) {
            self.user_files.push(p);
        }
    }
}
