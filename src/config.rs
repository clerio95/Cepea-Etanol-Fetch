//! Loads (and bootstraps) the TOML configuration that lives next to the exe.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    /// CEPEA/Esalq etanol indicator page to scrape.
    pub url: String,
    /// Folder where the resulting `cepea_etanol.json` is written.
    pub output_dir: String,
    /// Output filename (overwritten every time a change is detected).
    #[serde(default = "default_output_file")]
    pub output_file: String,
    /// HTTP timeout in seconds.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

fn default_output_file() -> String {
    "cepea_etanol.json".to_string()
}

fn default_timeout() -> u64 {
    30
}

impl Config {
    fn template() -> String {
        // Hand-written so the generated file carries explanatory comments.
        concat!(
            "# CepeaFetch configuration\n",
            "url = \"https://cepea.org.br/br/indicador/etanol.aspx\"\n",
            "\n",
            "# Folder where cepea_etanol.json will be written. Use a full path.\n",
            "# On Windows escape backslashes or use forward slashes, e.g.\n",
            "#   output_dir = \"C:/Users/voce/Documents/cepea\"\n",
            "output_dir = \"./output\"\n",
            "\n",
            "output_file = \"cepea_etanol.json\"\n",
            "timeout_secs = 30\n",
        )
        .to_string()
    }

    pub fn full_output_path(&self) -> PathBuf {
        Path::new(&self.output_dir).join(&self.output_file)
    }
}

/// Loads `config.toml` from `dir`. If it does not exist, writes a default
/// template there and returns `Ok(None)` so the caller can ask the user to
/// review it before the first real run.
pub fn load_or_bootstrap(dir: &Path) -> Result<Option<Config>> {
    let path = dir.join(CONFIG_FILE);
    if !path.exists() {
        std::fs::write(&path, Config::template())
            .with_context(|| format!("writing default config to {}", path.display()))?;
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("reading config {}", path.display()))?;
    let cfg: Config =
        toml::from_str(&raw).with_context(|| format!("parsing config {}", path.display()))?;
    Ok(Some(cfg))
}
