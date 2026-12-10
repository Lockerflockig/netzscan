//! Hilfsfunktionen für den Installer: Befehle anzeigen/ausführen, Rückfragen, Benutzer, Gruppen, Pfade.

use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

pub const GROUP: &str = "netscan";

/// Laufzeit-Einstellungen des Installers.
pub struct Ctx {
    pub dry_run: bool,
    pub yes: bool,
    /// `sudo` oder `doas`.
    pub elevate: Option<String>,
    pub user: String,
    pub uid: u32,
    pub home: PathBuf,
    /// Wurzel des Workspace (dort liegt Cargo.toml).
    pub root: PathBuf,
}

impl Ctx {
    pub fn new(dry_run: bool, yes: bool) -> Result<Ctx> {
        let uid = fs::metadata("/proc/self").context("cannot read /proc/self")?.uid();
        let user = capture(&["id", "-un"]).context("cannot determine user name (id -un)")?;
        let home =
            std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()).context("HOME is not set")?;
        let elevate = ["sudo", "doas"].iter().find(|t| find_tool(t).is_some()).map(|t| t.to_string());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask lives in the workspace").to_path_buf();
        Ok(Ctx { dry_run, yes, elevate, user, uid, home, root })
    }

    /// Zustandsordner, in dem auch netscan seine Daten ablegt.
    pub fn state_dir(&self) -> PathBuf {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| self.home.join(".local/state"))
            .join("netscan")
    }

    /// Konfigurationsordner (`$XDG_CONFIG_HOME` oder `~/.config`).
    pub fn config_dir(&self) -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| self.home.join(".config"))
    }

    /// Datenordner (`$XDG_DATA_HOME` oder `~/.local/share`).
    pub fn data_dir(&self) -> PathBuf {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| self.home.join(".local/share"))
    }

    /// Führt einen Befehl mit root-Rechten aus (`sudo`/`doas`).
    pub fn run_root(&self, args: &[&str]) -> Result<()> {
        self.exec(args, true)
    }

    fn exec(&self, args: &[&str], root: bool) -> Result<()> {
        let mut full: Vec<String> = Vec::new();
        if root {
            let Some(e) = &self.elevate else { bail!("neither sudo nor doas is installed") };
            full.push(e.clone());
        }
        full.extend(args.iter().map(|s| s.to_string()));
        let shown = full.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ");
        if self.dry_run {
            println!("  (dry run) $ {shown}");
            return Ok(());
        }
        println!("  $ {shown}");
        let status =
            Command::new(&full[0]).args(&full[1..]).status().with_context(|| format!("cannot run {}", full[0]))?;
        if !status.success() {
            bail!("command failed ({status}): {shown}");
        }
        Ok(())
    }

    /// Schreibt eine Datei als normaler Benutzer (atomar).
    pub fn write_user_file(&self, path: &Path, data: &[u8], mode: u32) -> Result<()> {
        if self.dry_run {
            println!("  (dry run) write {}", path.display());
            return Ok(());
        }
        println!("  write {}", path.display());
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let tmp = path.with_extension("netscan-tmp");
        fs::write(&tmp, data).with_context(|| format!("cannot write {}", tmp.display()))?;
        fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(mode))?;
        fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))?;
        Ok(())
    }

    /// Frage mit Vorgabe. Mit `--yes` oder ohne Eingabe (Enter/EOF) gilt die Vorgabe.
    pub fn ask(&self, prompt: &str, default: &str) -> String {
        if self.yes {
            println!("{prompt} {default}");
            return default.to_string();
        }
        print!("{prompt} ");
        io::stdout().flush().ok();
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
            println!();
            return default.to_string();
        }
        let line = line.trim();
        if line.is_empty() { default.to_string() } else { line.to_string() }
    }

    pub fn confirm(&self, prompt: &str, default: bool) -> bool {
        let hint = if default { "[Y/n]" } else { "[y/N]" };
        let a = self.ask(&format!("{prompt} {hint}"), if default { "y" } else { "n" });
        matches!(a.to_lowercase().as_str(), "y" | "yes" | "j" | "ja")
    }
}

/// Für die Anzeige von Befehlen: Argumente mit Sonderzeichen in einfache Anführungszeichen.
pub fn sh_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Führt einen Befehl aus und gibt stdout zurück (nur bei Erfolg).
pub fn capture(args: &[&str]) -> Option<String> {
    let out = Command::new(args[0]).args(&args[1..]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Sucht ein Programm in PATH und in den sbin-Ordnern (die bei normalen Benutzern oft fehlen).
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/usr/local/sbin", "/usr/sbin", "/sbin", "/usr/bin", "/bin"].map(PathBuf::from))
        .map(|d| d.join(name))
        .find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0))
}

/// Mitglieder einer Gruppe laut `/etc/group`. `None`, wenn es die Gruppe nicht gibt.
pub fn group_members(group: &str) -> Option<(u32, Vec<String>)> {
    let text = fs::read_to_string("/etc/group").ok()?;
    text.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.len() >= 4 && f[0] == group).then(|| {
            let gid = f[2].parse().unwrap_or(0);
            let members = f[3].split(',').filter(|m| !m.is_empty()).map(String::from).collect();
            (gid, members)
        })
    })
}

/// Gruppen, mit denen die aktuelle Sitzung tatsächlich läuft (nach `usermod` erst nach neuem Login).
pub fn active_groups() -> Vec<String> {
    capture(&["id", "-nG"]).map(|s| s.split_whitespace().map(String::from).collect()).unwrap_or_default()
}

/// Distro-Kennung aus `/etc/os-release` (z. B. `void`, `arch`, `debian`, `gentoo`).
pub fn distro() -> (String, String) {
    let text = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_default()
    };
    (get("ID"), get("ID_LIKE"))
}

/// Paketname für `setcap`/`getcap` auf dieser Distro.
pub fn libcap_package() -> &'static str {
    let (id, like) = distro();
    let is = |name: &str| id == name || like.split_whitespace().any(|l| l == name);
    if is("void") {
        "libcap-progs (xbps-install libcap-progs)"
    } else if is("arch") {
        "libcap (pacman -S libcap)"
    } else if is("debian") || is("ubuntu") {
        "libcap2-bin (apt install libcap2-bin)"
    } else if is("gentoo") {
        "sys-libs/libcap (emerge sys-libs/libcap)"
    } else {
        "libcap / libcap-progs / libcap2-bin (name depends on the distribution)"
    }
}

/// Nächster existierender Ordner (der Pfad selbst oder ein Elternordner).
pub fn nearest_existing(p: &Path) -> PathBuf {
    p.ancestors().find(|a| a.exists()).unwrap_or(Path::new("/")).to_path_buf()
}

/// Gehört der Pfad (bzw. sein nächster existierender Elternordner) diesem Benutzer?
pub fn owned_by(p: &Path, uid: u32) -> bool {
    fs::metadata(nearest_existing(p)).is_ok_and(|m| m.uid() == uid)
}

/// Prüft, ob ein Ordner für ein Programm mit Sonderrechten taugt: er und alle Elternordner
/// gehören root und sind für Gruppe/andere nicht beschreibbar. Noch nicht existierende Teile
/// legt der Installer als root an – die zählen als sicher.
pub fn check_root_dir(p: &Path) -> std::result::Result<(), String> {
    for a in p.ancestors() {
        let Ok(m) = fs::metadata(a) else { continue };
        if m.uid() != 0 {
            return Err(format!("{} is not owned by root", a.display()));
        }
        if m.mode() & 0o022 != 0 {
            return Err(format!("{} is writable by group or others (mode {:o})", a.display(), m.mode() & 0o7777));
        }
    }
    Ok(())
}

/// Legt einen privaten Ordner (0700) im Temp-Ordner an.
///
/// Eine feste Datei wie `/tmp/netscan-<pid>.desktop` könnte ein anderer Benutzer vorher anlegen und
/// zwischen Schreiben und `sudo install` austauschen. `mkdir` folgt dagegen keinem Symlink und
/// schlägt fehl, wenn der Name schon existiert – darin ist nur noch dieser Benutzer (und root).
pub fn private_temp_dir() -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let base = std::env::temp_dir();
    for attempt in 0..100u32 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or_default();
        let dir = base.join(format!("netscan-install-{}-{nanos:09}-{attempt}", std::process::id()));
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("cannot create {}", dir.display())),
        }
    }
    bail!("cannot create a private folder in {}", base.display())
}

/// Darf `uninstall` (bzw. `install` beim Ordnerwechsel) diese Datei als root löschen?
///
/// Die Liste stammt aus `install.json` im Home – also aus einer Datei, die jedes Programm des
/// Benutzers ändern kann. Deshalb nur, was netscan selbst anlegt: `…/bin/netscan`,
/// `…/netscan-probe`, `…/applications/netscan.desktop`, absolut und ohne `..`.
pub fn is_netscan_root_file(p: &Path) -> bool {
    if !p.is_absolute() || p.components().any(|c| !matches!(c, Component::RootDir | Component::Normal(_))) {
        return false;
    }
    let parent = p.parent().and_then(Path::file_name).and_then(|n| n.to_str()).unwrap_or_default();
    match p.file_name().and_then(|n| n.to_str()) {
        Some("netscan" | "netscan-gui") => parent == "bin",
        Some("netscan-probe") => true,
        Some("netscan.desktop" | "netscan-gui.desktop") => parent == "applications",
        _ => false,
    }
}

/// Darf `uninstall` diesen (leeren) Ordner als root entfernen? Nur Ordner auf dem Weg zum Probe,
/// die zu netscan gehören (`…/libexec`, `…/netscan`) – nie z. B. `/var/empty`.
pub fn is_netscan_root_dir(dir: &Path, probe: &Path) -> bool {
    is_netscan_root_file(probe)
        && probe.parent().is_some_and(|pd| pd.starts_with(dir))
        && dir.components().all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
        && dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| matches!(n, "netscan" | "libexec"))
}

/// Eine Exec-Zeile für `.desktop`-Dateien: Argument mit Sonderzeichen in "…", Sonderzeichen escapen.
pub fn desktop_quote(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./+,:@=".contains(c)) {
        s.to_string()
    } else {
        let mut q = String::from("\"");
        for c in s.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                q.push('\\');
            }
            q.push(c);
        }
        q.push('"');
        q
    }
}

/// Name der Login-Shell (`bash`, `fish`, `zsh`, …) aus `$SHELL`.
pub fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|s| Path::new(&s).file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

/// Wie man `dir` dauerhaft in den PATH der Shell `shell` aufnimmt.
pub fn path_hint(shell: &str, dir: &Path) -> String {
    let d = dir.display();
    match shell {
        "fish" => format!("Run once in fish:\n  fish_add_path {}", sh_quote(&d.to_string())),
        "zsh" => format!("Add this line to ~/.zshrc:\n  export PATH=\"{d}:$PATH\""),
        _ => format!("Add this line to ~/.bashrc:\n  export PATH=\"{d}:$PATH\""),
    }
}

/// `~` am Anfang durch das Home-Verzeichnis ersetzen.
pub fn expand_home(p: &str, home: &Path) -> PathBuf {
    if p == "~" {
        home.to_path_buf()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_hints() {
        let d = Path::new("/home/u/.local/bin");
        assert!(path_hint("fish", d).contains("fish_add_path /home/u/.local/bin"));
        assert!(path_hint("zsh", d).contains("~/.zshrc"));
        assert!(path_hint("bash", d).contains("~/.bashrc"));
        assert!(path_hint("", d).contains("~/.bashrc"));
    }

    #[test]
    fn quoting() {
        assert_eq!(sh_quote("/usr/local/bin"), "/usr/local/bin");
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
        assert_eq!(desktop_quote("/usr/local/bin/netscan"), "/usr/local/bin/netscan");
        assert_eq!(desktop_quote("/opt/my tools/netscan"), "\"/opt/my tools/netscan\"");
        assert_eq!(desktop_quote("/x/$HOME"), "\"/x/\\$HOME\"");
    }

    #[test]
    fn home_expansion() {
        let h = Path::new("/home/u");
        assert_eq!(expand_home("~/.local", h), PathBuf::from("/home/u/.local"));
        assert_eq!(expand_home("~", h), PathBuf::from("/home/u"));
        assert_eq!(expand_home("/opt/netscan", h), PathBuf::from("/opt/netscan"));
    }

    #[test]
    fn private_temp_dirs_are_new_and_closed() {
        let (a, b) = (private_temp_dir().unwrap(), private_temp_dir().unwrap());
        assert_ne!(a, b);
        assert_eq!(fs::metadata(&a).unwrap().mode() & 0o777, 0o700);
        fs::remove_dir(&a).ok();
        fs::remove_dir(&b).ok();
    }

    #[test]
    fn only_netscan_files_are_removed_as_root() {
        for ok in [
            "/usr/local/bin/netscan",
            "/usr/local/libexec/netscan/netscan-probe",
            "/srv/tools/netscan-probe",
            "/usr/local/share/applications/netscan.desktop",
            "/usr/local/bin/netscan-gui",
            "/usr/local/share/applications/netscan-gui.desktop",
        ] {
            assert!(is_netscan_root_file(Path::new(ok)), "{ok}");
        }
        for bad in [
            "/etc/sudoers",
            "/etc/netscan",
            "netscan-probe",
            "/usr/local/bin/../../etc/netscan-probe",
            "/usr/bin/../sbin/netscan",
            "/usr/local/share/netscan.desktop",
            "/usr/local/libexec/netscan-gui",
        ] {
            assert!(!is_netscan_root_file(Path::new(bad)), "{bad}");
        }
        let probe = Path::new("/usr/local/libexec/netscan/netscan-probe");
        assert!(is_netscan_root_dir(Path::new("/usr/local/libexec/netscan"), probe));
        assert!(is_netscan_root_dir(Path::new("/usr/local/libexec"), probe));
        assert!(!is_netscan_root_dir(Path::new("/usr/local"), probe));
        assert!(!is_netscan_root_dir(Path::new("/var/empty"), Path::new("/var/empty/netscan-probe")));
        assert!(!is_netscan_root_dir(Path::new("/opt/netscan"), probe), "nicht auf dem Weg zum Probe");
    }

    #[test]
    fn root_dir_check() {
        assert!(check_root_dir(Path::new("/tmp/netscan-x")).is_err(), "/tmp ist für alle beschreibbar");
    }
}
