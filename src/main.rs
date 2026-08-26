//! CepeaFetch — slim fetcher for the CEPEA/Esalq etanol indicators.
//!
//! Intended to run unattended (Windows Task Scheduler, friday afternoons).
//! It scrapes the etanol page, compares it against the last seen values, and
//! writes a JSON snapshot to the configured folder only when something changed.

mod cepea;
mod config;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};

use cepea::Snapshot;

const STATE_FILE: &str = "state.json";

/// Directory that holds the exe (and therefore config.toml / state.json).
fn base_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("locating current executable")?;
    Ok(exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(".")))
}

fn load_previous(path: &Path) -> Option<Snapshot> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_json(path: &Path, snap: &Snapshot) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating folder {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(snap).context("serializing snapshot")?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn run() -> Result<()> {
    let dir = base_dir()?;

    let cfg = match config::load_or_bootstrap(&dir)? {
        Some(cfg) => cfg,
        None => {
            println!(
                "Arquivo config.toml criado em {}. Edite 'output_dir' e rode novamente.",
                dir.join("config.toml").display()
            );
            return Ok(());
        }
    };

    let snap = cepea::fetch(&cfg.url_hidratado, &cfg.url_anidro, cfg.timeout_secs)?;
    if !snap.errors.is_empty() {
        eprintln!("Avisos durante o parsing: {}", snap.errors.join("; "));
    }

    let state_path = dir.join(STATE_FILE);
    let previous = load_previous(&state_path);

    let changed = match &previous {
        Some(prev) => snap.differs_from(prev),
        None => true, // first run: nothing stored yet -> treat as change
    };

    if !changed {
        println!("Sem alteracao nos indicadores CEPEA; nenhum arquivo gravado.");
        return Ok(());
    }

    let out_path = cfg.full_output_path();
    write_json(&out_path, &snap).context("gravando JSON de saida")?;
    write_json(&state_path, &snap).context("atualizando estado local")?;

    println!(
        "Alteracao detectada; JSON gravado em {}.",
        out_path.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erro: {e:#}");
            ExitCode::FAILURE
        }
    }
}
