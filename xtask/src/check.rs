//! `cargo xtask check`: prüft die Installation, ohne etwas zu ändern.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use anyhow::Result;

use crate::manifest::Manifest;
use crate::sys::{self, Ctx, GROUP};

struct Report {
    failed: bool,
}

impl Report {
    fn ok(&mut self, msg: impl AsRef<str>) {
        println!("  ✓ {}", msg.as_ref());
    }
    fn warn(&mut self, msg: impl AsRef<str>) {
        println!("  ! {}", msg.as_ref());
    }
    fn fail(&mut self, msg: impl AsRef<str>) {
        println!("  ✗ {}", msg.as_ref());
        self.failed = true;
    }
}

pub fn check(ctx: &Ctx, prefix: Option<PathBuf>) -> Result<bool> {
    let mut r = Report { failed: false };
    let m = Manifest::load(ctx);
    let (bin, probe, desktop) = match (&prefix, &m) {
        (Some(p), _) => (p.join("bin/netscan"), p.join("libexec/netscan/netscan-probe"), None),
        (None, Some(m)) => (m.bin.clone(), m.probe.clone(), m.desktop.clone()),
        (None, None) => {
            println!("No installation record ({}).", Manifest::path(ctx).display());
            println!("Checking the default location /usr/local instead.");
            (PathBuf::from("/usr/local/bin/netscan"), PathBuf::from("/usr/local/libexec/netscan/netscan-probe"), None)
        }
    };

    println!("netscan");
    match fs::metadata(&bin) {
        Ok(md) if md.mode() & 0o111 != 0 => {
            let v = sys::capture(&[&bin.to_string_lossy(), "--version"]).unwrap_or_else(|| "?".into());
            r.ok(format!("{} ({v})", bin.display()));
        }
        Ok(_) => r.fail(format!("{} is not executable", bin.display())),
        Err(_) => r.fail(format!("{} is missing – run: cargo xtask install", bin.display())),
    }
    let bin_dir = bin.parent().map(PathBuf::from).unwrap_or_default();
    if std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == bin_dir)) {
        r.ok(format!("{} is in PATH", bin_dir.display()));
    } else {
        r.warn(format!("{} is not in PATH. {}", bin_dir.display(), sys::path_hint(&sys::login_shell(), &bin_dir)));
    }

    println!("netscan-probe");
    let gid = sys::group_members(GROUP).map(|(g, _)| g);
    match fs::metadata(&probe) {
        Err(_) => r.fail(format!("{} is missing – run: cargo xtask install", probe.display())),
        Ok(md) => {
            if md.uid() == 0 && Some(md.gid()) == gid && md.mode() & 0o7777 == 0o750 {
                r.ok(format!("{} (root:{GROUP}, 0750)", probe.display()));
            } else {
                r.fail(format!(
                    "{}: owner {}:{}, mode {:o} – expected root:{GROUP} 0750",
                    probe.display(),
                    md.uid(),
                    md.gid(),
                    md.mode() & 0o7777
                ));
            }
            let caps = sys::find_tool("getcap")
                .and_then(|g| sys::capture(&[&g.to_string_lossy(), &probe.to_string_lossy()]))
                .unwrap_or_default();
            if caps.contains("cap_net_raw") {
                r.ok("capability cap_net_raw is set");
            } else {
                r.fail("capability cap_net_raw is missing – run: cargo xtask install");
            }
        }
    }
    match probe.parent().map(sys::check_root_dir) {
        Some(Ok(())) => r.ok("folder and parents belong to root"),
        Some(Err(why)) => r.fail(format!("unsafe folder: {why}")),
        None => {}
    }

    println!("group {GROUP}");
    match sys::group_members(GROUP) {
        None => r.fail(format!("group {GROUP} does not exist – run: cargo xtask install")),
        Some((_, members)) if !members.contains(&ctx.user) => {
            r.fail(format!("{} is not a member – run: cargo xtask install", ctx.user))
        }
        Some(_) => {
            r.ok(format!("{} is a member", ctx.user));
            if sys::active_groups().iter().any(|g| g == GROUP) {
                r.ok("active in this session");
            } else {
                r.fail(format!("not active yet – log out and in again (or: newgrp {GROUP})"));
            }
        }
    }
    if probe.exists() {
        match sys::capture(&[&probe.to_string_lossy(), "--version"]) {
            Some(v) => r.ok(format!("you can run it ({v})")),
            None => r.fail("you cannot run netscan-probe yet (group not active?)"),
        }
    }

    if let Some(gui) = m.as_ref().and_then(|m| m.gui_bin.as_ref()) {
        println!("netscan-gui");
        match fs::metadata(gui) {
            Ok(md) if md.mode() & 0o111 != 0 => r.ok(gui.display().to_string()),
            Ok(_) => r.fail(format!("{} is not executable", gui.display())),
            Err(_) => r.fail(format!("{} is missing – run: cargo xtask install --gui", gui.display())),
        }
        match m.as_ref().and_then(|m| m.gui_desktop.as_ref()) {
            Some(d) if d.exists() => r.ok(format!("menu entry {}", d.display())),
            Some(d) => r.warn(format!("menu entry {} is missing", d.display())),
            None => {}
        }
    }

    println!("other");
    match &desktop {
        Some(d) if d.exists() => r.ok(format!("menu entry {}", d.display())),
        Some(d) => r.warn(format!("menu entry {} is missing", d.display())),
        None => {}
    }
    if fs::metadata("/usr/local/sbin/netscan-raw").is_ok() {
        r.warn(
            "old Python version still present (/usr/local/sbin/netscan-raw) – cargo xtask install offers to remove it",
        );
    }

    println!("{}", if r.failed { "\nProblems found." } else { "\nAll good." });
    Ok(!r.failed)
}
