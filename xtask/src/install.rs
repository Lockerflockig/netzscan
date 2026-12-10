//! `cargo xtask install` und `cargo xtask uninstall`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::manifest::Manifest;
use crate::sys::{self, Ctx, GROUP};

#[derive(clap::Args)]
pub struct Args {
    /// Installation folder (otherwise you are asked), e.g. /usr/local, /opt/netscan, ~/.local
    #[arg(long)]
    pub prefix: Option<String>,
    /// Folder for netscan-probe (must belong to root); default depends on --prefix
    #[arg(long)]
    pub probe_dir: Option<PathBuf>,
    /// Terminal for the menu entry, e.g. "foot" or "kitty {}" ({} = netscan); empty = launcher decides
    #[arg(long)]
    pub terminal: Option<String>,
    /// Also build and install the desktop app netscan-gui (needs npm and WebKitGTK 4.1)
    #[arg(long)]
    pub gui: bool,
    /// Only show what would be done
    #[arg(long)]
    pub dry_run: bool,
    /// Accept all defaults without asking
    #[arg(short, long)]
    pub yes: bool,
}

/// Wohin welche Datei kommt.
struct Layout {
    prefix: PathBuf,
    user_prefix: bool,
    bin: PathBuf,
    probe_dir: PathBuf,
    probe: PathBuf,
    desktop: PathBuf,
    gui_bin: PathBuf,
    gui_desktop: PathBuf,
}

const MENU: &str = "\
Where should netscan be installed?
  1) /usr/local      (default, for all members of the group netscan)
  2) /opt/netscan
  3) ~/.local        (only for you)
  4) other folder";

fn choose_prefix(ctx: &Ctx, args: &Args, previous: Option<&Manifest>) -> Result<PathBuf> {
    let raw = match &args.prefix {
        Some(p) => p.clone(),
        None => {
            println!("{MENU}");
            let default_choice = match previous.map(|m| m.prefix.to_string_lossy().to_string()) {
                Some(p) if p == "/usr/local" => "1".to_string(),
                Some(p) if p == "/opt/netscan" => "2".to_string(),
                Some(p) if Path::new(&p) == ctx.home.join(".local") => "3".to_string(),
                Some(p) => p,
                None => "1".to_string(),
            };
            match ctx.ask(&format!("Choice [{default_choice}]:"), &default_choice).as_str() {
                "1" => "/usr/local".into(),
                "2" => "/opt/netscan".into(),
                "3" => "~/.local".into(),
                "4" => ctx.ask("Folder:", ""),
                other => other.to_string(),
            }
        }
    };
    let p = sys::expand_home(raw.trim(), &ctx.home);
    if !p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        bail!("the installation folder must be an absolute path without '..': {}", p.display());
    }
    Ok(p)
}

fn layout(ctx: &Ctx, prefix: PathBuf, probe_dir: Option<PathBuf>) -> Layout {
    let user_prefix = prefix.starts_with(&ctx.home) || sys::owned_by(&prefix, ctx.uid);
    let probe_dir = probe_dir.unwrap_or_else(|| {
        if user_prefix { PathBuf::from("/usr/local/libexec/netscan") } else { prefix.join("libexec/netscan") }
    });
    let desktop = if user_prefix {
        ctx.home.join(".local/share/applications/netscan.desktop")
    } else {
        PathBuf::from("/usr/local/share/applications/netscan.desktop")
    };
    Layout {
        bin: prefix.join("bin/netscan"),
        gui_bin: prefix.join("bin/netscan-gui"),
        gui_desktop: desktop.with_file_name("netscan-gui.desktop"),
        probe: probe_dir.join("netscan-probe"),
        probe_dir,
        desktop,
        user_prefix,
        prefix,
    }
}

fn desktop_entry(bin: &Path, terminal: &str) -> String {
    let path = sys::desktop_quote(&bin.to_string_lossy());
    let (exec, term) = match terminal.trim() {
        "" => (path, "true"),
        t if t.contains("{}") => (t.replace("{}", &path), "false"),
        t => (format!("{t} -e {path}"), "false"),
    };
    include_str!("../templates/netscan.desktop").replace("{exec}", &exec).replace("{terminal}", term)
}

fn gui_desktop_entry(bin: &Path) -> String {
    include_str!("../templates/netscan-gui.desktop").replace("{exec}", &sys::desktop_quote(&bin.to_string_lossy()))
}

/// Paket mit den WebKitGTK-Headern, je nach Distribution.
fn webkit_package() -> &'static str {
    let (id, like) = sys::distro();
    let is = |name: &str| id == name || like.split_whitespace().any(|l| l == name);
    if is("void") {
        "webkit2gtk-devel (xbps-install webkit2gtk-devel)"
    } else if is("arch") {
        "webkit2gtk-4.1 (pacman -S webkit2gtk-4.1)"
    } else if is("debian") || is("ubuntu") {
        "libwebkit2gtk-4.1-dev (apt install libwebkit2gtk-4.1-dev)"
    } else if is("fedora") {
        "webkit2gtk4.1-devel (dnf install webkit2gtk4.1-devel)"
    } else {
        "the WebKitGTK 4.1 development package of your distribution"
    }
}

/// Kann die GUI gebaut werden? npm und WebKitGTK 4.1 (über pkg-config).
fn gui_requirements() -> Result<()> {
    let mut missing = Vec::new();
    if sys::find_tool("npm").is_none() {
        missing.push("npm (Node.js 20 or newer)".to_string());
    }
    match sys::find_tool("pkg-config") {
        None => missing.push("pkg-config".to_string()),
        Some(pc) => {
            let found = Command::new(pc).args(["--exists", "webkit2gtk-4.1"]).status().is_ok_and(|s| s.success());
            if !found {
                missing.push(format!("WebKitGTK 4.1: {}", webkit_package()));
            }
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        bail!("the desktop app needs:\n  {}\n  (or install without --gui)", missing.join("\n  "))
    }
}

/// Führt einen Befehl als normaler Benutzer im Ordner `dir` aus (zeigt ihn vorher an).
fn run_user(ctx: &Ctx, dir: &Path, env: &[(&str, &str)], args: &[&str]) -> Result<()> {
    let shown: Vec<String> = env
        .iter()
        .map(|(k, v)| format!("{k}={}", sys::sh_quote(v)))
        .chain(args.iter().map(|a| sys::sh_quote(a)))
        .collect();
    let rel = dir.strip_prefix(&ctx.root).unwrap_or(dir);
    println!(
        "  {}$ {}",
        if rel.as_os_str().is_empty() { String::new() } else { format!("{} ", rel.display()) },
        shown.join(" ")
    );
    if ctx.dry_run {
        return Ok(());
    }
    let ok = Command::new(args[0])
        .args(&args[1..])
        .envs(env.iter().copied())
        .current_dir(dir)
        .status()
        .with_context(|| format!("cannot run {}", args[0]))?
        .success();
    if !ok {
        bail!("command failed: {}", shown.join(" "));
    }
    Ok(())
}

/// Kopiert ein Programm nach `dst` – als Benutzer oder per sudo/doas als root.
fn install_program(ctx: &Ctx, m: &mut Manifest, user: bool, src: &Path, dst: &Path) -> Result<()> {
    let (src_s, dst_s) = (src.to_string_lossy(), dst.to_string_lossy());
    if user {
        if ctx.dry_run {
            println!("  (dry run) copy {src_s} → {dst_s}");
        } else {
            let data = fs::read(src).with_context(|| format!("cannot read {src_s}"))?;
            ctx.write_user_file(dst, &data, 0o755)?;
        }
        m.add_user_file(dst.to_path_buf());
    } else {
        ctx.run_root(&["install", "-D", "-m", "0755", "-o", "root", "-g", "root", &src_s, &dst_s])?;
        m.add_root_file(dst.to_path_buf());
    }
    Ok(())
}

/// Schreibt einen Menüeintrag – als Benutzer oder per sudo/doas als root.
fn install_desktop(ctx: &Ctx, m: &mut Manifest, user: bool, dst: &Path, entry: &str) -> Result<()> {
    if user {
        ctx.write_user_file(dst, entry.as_bytes(), 0o644)?;
        m.add_user_file(dst.to_path_buf());
        return Ok(());
    }
    let dst_s = dst.to_string_lossy().to_string();
    let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let root_install =
        |src: &str| ctx.run_root(&["install", "-D", "-m", "0644", "-o", "root", "-g", "root", src, &dst_s]);
    if ctx.dry_run {
        root_install(&format!("<private temp folder>/{name}"))?;
    } else {
        // Zwischendatei in einem eigenen 0700-Ordner, neu angelegt (create_new): niemand sonst
        // kann sie vorher anlegen oder vor dem `sudo install` austauschen.
        let dir = sys::private_temp_dir()?;
        let tmp = dir.join(&name);
        let res = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()))
            .with_context(|| format!("cannot write {}", tmp.display()))
            .and_then(|()| root_install(&tmp.to_string_lossy()));
        fs::remove_dir_all(&dir).ok();
        res?;
    }
    m.add_root_file(dst.to_path_buf());
    Ok(())
}

/// Reste der Python-Version (netscan-void-install.sh).
fn old_python_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let raw = Path::new("/usr/local/sbin/netscan-raw");
    let bin = Path::new("/usr/local/bin/netscan");
    let bin_is_python =
        fs::read(bin).is_ok_and(|b| b.starts_with(b"#!") && b.windows(6).take(200).any(|w| w == b"python"));
    if raw.exists() || bin_is_python {
        if raw.exists() {
            v.push(raw.to_path_buf());
        }
        if bin_is_python {
            v.push(bin.to_path_buf());
        }
        // Liegt in einem Ordner, den nur root lesen darf – einfach mit entfernen.
        v.push(PathBuf::from("/etc/sudoers.d/netscan"));
    }
    v
}

pub fn install(ctx: &Ctx, args: &Args) -> Result<bool> {
    println!("netscan installer{}\n", if ctx.dry_run { " (dry run – nothing is changed)" } else { "" });
    if ctx.uid == 0 {
        bail!("please run as your normal user, not as root or with sudo – the root steps use sudo/doas themselves");
    }
    let Some(elevate) = &ctx.elevate else { bail!("neither sudo nor doas is installed – one of them is needed") };
    let missing: Vec<&str> = ["setcap", "getcap", "groupadd", "usermod", "install"]
        .into_iter()
        .filter(|t| sys::find_tool(t).is_none())
        .collect();
    if !missing.is_empty() {
        let mut msg = format!("missing programs: {}", missing.join(", "));
        if missing.contains(&"setcap") || missing.contains(&"getcap") {
            msg += &format!("\n  setcap/getcap are in the package {}", sys::libcap_package());
        }
        bail!(msg);
    }

    let previous = Manifest::load(ctx);
    let prefix = choose_prefix(ctx, args, previous.as_ref())?;
    let lay = layout(ctx, prefix, args.probe_dir.clone());
    let gui = args.gui
        || previous.as_ref().is_some_and(|m| m.gui_bin.is_some())
            && ctx.confirm("The desktop app netscan-gui is installed – build and update it too?", true);
    if gui {
        gui_requirements()?;
    }
    if let Err(why) = sys::check_root_dir(&lay.probe_dir) {
        bail!(
            "{} is not safe for netscan-probe: {why}.\n  Choose another folder with --probe-dir (it and all parent folders must belong to root).",
            lay.probe_dir.display()
        );
    }

    let terminal = match &args.terminal {
        Some(t) => t.clone(),
        None => {
            let env_term = std::env::var("TERMINAL").unwrap_or_default();
            ctx.ask(
                &format!(
                    "Terminal for the menu entry (e.g. foot, alacritty, \"kitty {{}}\"; empty = launcher decides) [{env_term}]:"
                ),
                &env_term,
            )
        }
    };

    println!("\nPlan:");
    println!("  netscan          → {}{}", lay.bin.display(), if lay.user_prefix { "" } else { "  (root)" });
    println!("  netscan-probe    → {}  (root:{GROUP} 0750, cap_net_raw)", lay.probe.display());
    println!("  menu entry       → {}", lay.desktop.display());
    if gui {
        println!("  netscan-gui      → {}{}", lay.gui_bin.display(), if lay.user_prefix { "" } else { "  (root)" });
        println!("  its menu entry   → {}", lay.gui_desktop.display());
    }
    println!("  group            → {GROUP}, with member {}", ctx.user);
    println!("  root commands via {elevate}\n");
    if !ctx.confirm("Continue?", true) {
        println!("Cancelled.");
        return Ok(false);
    }

    // 1. Bauen (als normaler Benutzer) – der Pfad zum Probe wird fest eingetragen.
    println!("\n[1/6] Building …");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let probe_str = lay.probe.to_string_lossy().to_string();
    println!(
        "  $ NETSCAN_PROBE_PATH={} {cargo} build --release -p netscan -p netscan-probe",
        sys::sh_quote(&probe_str)
    );
    if !ctx.dry_run {
        let ok = Command::new(&cargo)
            .args(["build", "--release", "-p", "netscan", "-p", "netscan-probe"])
            .env("NETSCAN_PROBE_PATH", &probe_str)
            .current_dir(&ctx.root)
            .status()
            .context("cannot run cargo")?
            .success();
        if !ok {
            bail!("build failed");
        }
    }
    let built = ctx.root.join("target/release");
    // Die GUI ist ein eigener Cargo-Workspace (braucht WebKitGTK); die Oberfläche wird vorher
    // mit npm gebaut und in das Programm eingebettet.
    let gui_dir = ctx.root.join("netscan-gui");
    let gui_built = gui_dir.join("src-tauri/target/release/netscan-gui");
    if gui {
        println!("  desktop app:");
        let lock = if gui_dir.join("node_modules").is_dir() { "install" } else { "ci" };
        run_user(ctx, &gui_dir, &[], &["npm", lock, "--no-audit", "--no-fund"])?;
        run_user(ctx, &gui_dir, &[], &["npm", "run", "build"])?;
        run_user(
            ctx,
            &gui_dir.join("src-tauri"),
            &[("NETSCAN_PROBE_PATH", &probe_str)],
            &[&cargo, "build", "--release", "--features", "custom-protocol"],
        )?;
    }

    let mut m = previous.clone().unwrap_or_default();
    m.version = 1;

    // 2. Gruppe
    println!("\n[2/6] Group {GROUP} …");
    let mut relogin = false;
    match sys::group_members(GROUP) {
        None => {
            ctx.run_root(&["groupadd", "--system", GROUP])?;
            m.group_created = true;
            ctx.run_root(&["usermod", "-aG", GROUP, &ctx.user])?;
            relogin = true;
        }
        Some((_, members)) if !members.contains(&ctx.user) => {
            ctx.run_root(&["usermod", "-aG", GROUP, &ctx.user])?;
            relogin = true;
        }
        Some(_) => println!("  {} is already a member", ctx.user),
    }
    if !relogin && !sys::active_groups().iter().any(|g| g == GROUP) {
        relogin = true;
    }

    // 3. Alte Python-Version
    println!("\n[3/6] Old Python version …");
    let old = old_python_files();
    if old.is_empty() {
        println!("  none found");
    } else {
        println!("  found: {}", old.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
        println!("  (your ignore list and history stay; they are taken over later)");
        if ctx.confirm("  Remove the old Python version?", true) {
            let mut cmd = vec!["rm", "-f"];
            let strs: Vec<String> = old.iter().map(|p| p.to_string_lossy().to_string()).collect();
            cmd.extend(strs.iter().map(String::as_str));
            ctx.run_root(&cmd)?;
        }
    }

    // Ordner gewechselt? Dann die alte Installation anbieten zu entfernen.
    if let Some(prev) = &previous {
        let keep = [&lay.bin, &lay.probe, &lay.desktop, &lay.gui_bin, &lay.gui_desktop];
        let stale: Vec<PathBuf> = [
            Some(&prev.bin),
            Some(&prev.probe),
            prev.desktop.as_ref(),
            prev.gui_bin.as_ref(),
            prev.gui_desktop.as_ref(),
        ]
        .into_iter()
        .flatten()
        .filter(|p| !keep.contains(p) && p.exists())
        .cloned()
        .collect();
        if !stale.is_empty() {
            println!("\nPrevious installation in {}:", prev.prefix.display());
            for p in &stale {
                println!("  {}", p.display());
            }
            if ctx.confirm("Remove it?", true) {
                for p in &stale {
                    if m.root_files.contains(p) {
                        if sys::is_netscan_root_file(p) {
                            ctx.run_root(&["rm", "-f", &p.to_string_lossy()])?;
                        } else {
                            println!("  ! skipped {} – not a netscan file (install.json changed?)", p.display());
                        }
                    } else if ctx.dry_run {
                        println!("  (dry run) remove {}", p.display());
                    } else {
                        fs::remove_file(p).ok();
                        println!("  removed {}", p.display());
                    }
                    m.root_files.retain(|f| f != p);
                    m.user_files.retain(|f| f != p);
                }
            }
        }
    }

    // 4. Programme
    println!("\n[4/6] Programs …");
    let src_bin = built.join("netscan").to_string_lossy().to_string();
    install_program(ctx, &mut m, lay.user_prefix, Path::new(&src_bin), &lay.bin)?;
    if gui {
        install_program(ctx, &mut m, lay.user_prefix, &gui_built, &lay.gui_bin)?;
        m.gui_bin = Some(lay.gui_bin.clone());
    }
    if !lay.probe_dir.exists() {
        // Elternordner zuerst merken, damit uninstall sie (wenn leer) in umgekehrter Reihenfolge entfernt.
        for d in lay.probe_dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
            if !d.exists() && !m.root_dirs.contains(&d.to_path_buf()) {
                m.root_dirs.push(d.to_path_buf());
            }
        }
        let dir_s = lay.probe_dir.to_string_lossy().to_string();
        ctx.run_root(&["install", "-d", "-m", "0755", "-o", "root", "-g", "root", &dir_s])?;
    }
    let src_probe = built.join("netscan-probe").to_string_lossy().to_string();
    ctx.run_root(&["install", "-m", "0750", "-o", "root", "-g", GROUP, &src_probe, &probe_str])?;
    ctx.run_root(&["setcap", "cap_net_raw=ep", &probe_str])?;
    m.add_root_file(lay.probe.clone());
    if !ctx.dry_run {
        let getcap = sys::find_tool("getcap").expect("checked above");
        let caps = sys::capture(&[&getcap.to_string_lossy(), &probe_str]).unwrap_or_default();
        if !caps.contains("cap_net_raw") {
            bail!(
                "the capability was not stored on {} – the file system may not support it (NFS, some encrypted \
                 or nosuid mounts). Use another folder with --probe-dir.",
                lay.probe.display()
            );
        }
        println!("  ✓ {caps}");
    }

    // 5. Startmenü
    println!("\n[5/6] Menu entry …");
    install_desktop(ctx, &mut m, lay.user_prefix, &lay.desktop, &desktop_entry(&lay.bin, &terminal))?;
    m.desktop = Some(lay.desktop.clone());
    if gui {
        install_desktop(ctx, &mut m, lay.user_prefix, &lay.gui_desktop, &gui_desktop_entry(&lay.gui_bin))?;
        m.gui_desktop = Some(lay.gui_desktop.clone());
    }

    // 6. Shell-Vervollständigung (nur für diesen Benutzer): bash immer, fish und zsh wenn vorhanden.
    println!("\n[6/6] Shell completion …");
    let shell = sys::login_shell();
    for (name, path) in completion_files(ctx) {
        let wanted = name == "bash" || shell == name || sys::find_tool(name).is_some();
        if !wanted {
            continue;
        }
        if ctx.dry_run {
            println!("  (dry run) write {}", path.display());
        } else if let Some(text) = sys::capture(&[&src_bin, "completions", name]) {
            ctx.write_user_file(&path, text.as_bytes(), 0o644)?;
        } else {
            println!("  ! could not create the {name} completion");
            continue;
        }
        m.add_user_file(path);
    }
    if shell == "zsh" {
        println!("  zsh: make sure {} is in your fpath (before compinit).", zsh_completion_dir(ctx).display());
    }

    m.prefix = lay.prefix.clone();
    m.bin = lay.bin.clone();
    m.probe = lay.probe.clone();
    if !ctx.dry_run {
        m.save(ctx)?;
    }

    println!("\nDone.");
    let bin_dir = lay.bin.parent().expect("bin has a parent");
    let in_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == bin_dir));
    if !in_path {
        println!("Note: {} is not in your PATH. {}", bin_dir.display(), sys::path_hint(&shell, bin_dir));
    }
    if relogin {
        println!(
            "Important: log out and in again so that the group '{GROUP}' becomes active (or for this shell: newgrp {GROUP})."
        );
    }
    println!(
        "Start with: netscan{}     Check: cargo xtask check",
        if gui { "  (or the desktop app: netscan-gui)" } else { "" }
    );
    Ok(true)
}

fn zsh_completion_dir(ctx: &Ctx) -> PathBuf {
    ctx.data_dir().join("zsh/site-functions")
}

/// Wohin die Vervollständigung für welche Shell kommt (Benutzerordner, kein root nötig).
fn completion_files(ctx: &Ctx) -> [(&'static str, PathBuf); 3] {
    [
        ("bash", ctx.data_dir().join("bash-completion/completions/netscan")),
        ("fish", ctx.config_dir().join("fish/completions/netscan.fish")),
        ("zsh", zsh_completion_dir(ctx).join("_netscan")),
    ]
}

pub fn uninstall(ctx: &Ctx) -> Result<bool> {
    if ctx.uid == 0 {
        bail!("please run as your normal user, not as root or with sudo");
    }
    let Some(m) = Manifest::load(ctx) else {
        bail!("no installation record found ({}) – nothing to do", Manifest::path(ctx).display());
    };
    // install.json liegt im Home und ist für jedes Programm des Benutzers beschreibbar: als root
    // wird nur gelöscht, was wie eine netscan-Datei aussieht.
    let (root_files, foreign): (Vec<&PathBuf>, Vec<&PathBuf>) =
        m.root_files.iter().partition(|p| sys::is_netscan_root_file(p));
    let root_dirs: Vec<&PathBuf> = m.root_dirs.iter().filter(|d| sys::is_netscan_root_dir(d, &m.probe)).collect();
    println!("This removes:");
    for p in root_files.iter().copied().chain(&m.user_files) {
        println!("  {}", p.display());
    }
    for d in &root_dirs {
        println!("  {}/ (if empty)", d.display());
    }
    for p in &foreign {
        println!("  ! skipped {} – not a netscan file (install.json changed?)", p.display());
    }
    if !ctx.confirm("Continue?", true) {
        println!("Cancelled.");
        return Ok(false);
    }
    if !root_files.is_empty() {
        let strs: Vec<String> = root_files.iter().map(|p| p.to_string_lossy().to_string()).collect();
        let mut cmd = vec!["rm", "-f"];
        cmd.extend(strs.iter().map(String::as_str));
        ctx.run_root(&cmd)?;
    }
    for p in &m.user_files {
        if ctx.dry_run {
            println!("  (dry run) remove {}", p.display());
        } else if fs::remove_file(p).is_ok() {
            println!("  removed {}", p.display());
        }
    }
    for d in root_dirs.iter().rev() {
        if d.exists() && fs::read_dir(d).is_ok_and(|mut r| r.next().is_none()) {
            ctx.run_root(&["rmdir", &d.to_string_lossy()])?;
        }
    }
    if m.group_created && sys::group_members(GROUP).is_some() {
        let members = sys::group_members(GROUP).map(|(_, m)| m).unwrap_or_default();
        println!("The group '{GROUP}' has the members: {}", members.join(", "));
        if ctx.confirm("Remove the group too?", false) {
            ctx.run_root(&["groupdel", GROUP])?;
        }
    }
    if !ctx.dry_run {
        fs::remove_file(Manifest::path(ctx)).ok();
    }
    println!("Done. Your scan data stays in {} (delete it yourself if you like).", ctx.state_dir().display());
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_variants() {
        let bin = Path::new("/usr/local/bin/netscan");
        let e = desktop_entry(bin, "");
        assert!(e.contains("Exec=/usr/local/bin/netscan\n") && e.contains("Terminal=true\n"), "{e}");
        let e = desktop_entry(bin, "foot");
        assert!(e.contains("Exec=foot -e /usr/local/bin/netscan\n") && e.contains("Terminal=false\n"));
        let e = desktop_entry(Path::new("/opt/my tools/bin/netscan"), "kitty {}");
        assert!(e.contains("Exec=kitty \"/opt/my tools/bin/netscan\"\n"), "{e}");
    }

    #[test]
    fn gui_desktop_entry_has_no_terminal() {
        let e = gui_desktop_entry(Path::new("/opt/my tools/bin/netscan-gui"));
        assert!(e.contains("Exec=\"/opt/my tools/bin/netscan-gui\"\n") && e.contains("Terminal=false\n"), "{e}");
    }
}
