//! Kommandozeile (clap). Ohne Unterbefehl wird gescannt; später startet dort die TUI.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "netscan", version, about = "Shows all devices on the current network")]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Scan once and print a table
    Scan(ScanArgs),
    /// Search for devices (not implemented yet – step 8)
    Find {
        #[arg(required = true)]
        filter: Vec<String>,
    },
    /// Rescan periodically (not implemented yet – step 8)
    Watch,
    /// Manage this network's ignore list (known devices are hidden)
    Ignore {
        #[command(subcommand)]
        cmd: IgnoreCmd,
    },
    /// Own names for devices (not implemented yet – step 9)
    Alias,
    /// Known networks
    Net {
        #[command(subcommand)]
        cmd: NetCmd,
    },
    /// Saved scans of the current network (last 3)
    History {
        #[command(subcommand)]
        cmd: Option<HistoryCmd>,
    },
    /// Wake-on-LAN (not implemented yet – step 9)
    Wol,
    /// Print shell completions
    Completions { shell: clap_complete::Shell },
}

#[derive(Debug, Default, clap::Args)]
pub struct ScanArgs {
    /// Show and scan everything, ignoring the ignore list once
    #[arg(short, long)]
    pub all: bool,
    /// Additionally save the result as CSV
    #[arg(long, value_name = "FILE")]
    pub csv: Option<PathBuf>,
    /// Print JSON instead of a table
    #[arg(long)]
    pub json: bool,
    /// Do not look up device names (faster)
    #[arg(long)]
    pub no_names: bool,
}

#[derive(Debug, Subcommand)]
pub enum IgnoreCmd {
    /// Put devices on the ignore list (IP or MAC); --all-current scans and adds everything found
    Add {
        #[arg(long)]
        all_current: bool,
        #[arg(value_name = "IP|MAC")]
        targets: Vec<String>,
    },
    /// Remove a device from the ignore list
    Rm {
        #[arg(value_name = "IP|MAC")]
        target: String,
    },
    /// Empty the ignore list and switch skip mode off
    Clear,
    /// Show the ignore list
    List,
    /// on: do not scan ignored addresses at all; off: scan them, but hide them
    Skip {
        #[arg(value_parser = ["on", "off"])]
        mode: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum NetCmd {
    /// List all known networks
    List,
    /// Give the current network a name
    Rename { name: String },
}

#[derive(Debug, Subcommand)]
pub enum HistoryCmd {
    /// List saved scans (default)
    List,
    /// Show saved scan N (1 = last)
    Show {
        #[arg(value_parser = clap::value_parser!(u32).range(1..))]
        n: u32,
    },
    /// Differences between two saved scans (default: 2 → 1)
    Compare {
        #[arg(default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..))]
        older: u32,
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        newer: u32,
    },
}
