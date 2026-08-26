//! Loads (and bootstraps) the TOML configuration that lives next to the exe.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    /// Old single-page CEPEA URL. Kept only so pre-existing `config.toml`
    /// files still parse; cepea.org.br now answers 403 behind a Cloudflare
    /// managed challenge, so this is no longer fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Page carrying the weekly hidratado indicator.
    #[serde(default = "default_url_hidratado")]
    pub url_hidratado: String,
    /// Page carrying the weekly anidro indicator.
    #[serde(default = "default_url_anidro")]
    pub url_anidro: String,
    /// Folder where the resulting `cepea_etanol.json` is written.
    pub output_dir: String,
    /// Output filename (overwritten every time a change is detected).
    #[serde(default = "default_output_file")]
    pub output_file: String,
    /// HTTP timeout in seconds.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

const URL_HIDRATADO: &str = "https://www.noticiasagricolas.com.br/cotacoes/sucroenergetico/indicador-semanal-etanol-hidratado-cepea-esalq";
const URL_ANIDRO: &str = "https://www.noticiasagricolas.com.br/cotacoes/sucroenergetico/indicador-semanal-etanol-anidro-cepea-esalq";

fn default_url_hidratado() -> String {
    URL_HIDRATADO.to_string()
}

fn default_url_anidro() -> String {
    URL_ANIDRO.to_string()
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
        format!(
            concat!(
                "# CepeaFetch configuration\n",
                "\n",
                "# Source pages for the weekly etanol indicators. These republish the\n",
                "# CEPEA/Esalq indicators; cepea.org.br itself sits behind a Cloudflare\n",
                "# challenge and answers 403 to non-browser clients.\n",
                "url_hidratado = \"{hidratado}\"\n",
                "url_anidro = \"{anidro}\"\n",
                "\n",
                "# Folder where cepea_etanol.json will be written. Use a full path.\n",
                "# On Windows escape backslashes or use forward slashes, e.g.\n",
                "#   output_dir = \"C:/Users/voce/Documents/cepea\"\n",
                "output_dir = \"./output\"\n",
                "\n",
                "output_file = \"cepea_etanol.json\"\n",
                "timeout_secs = 30\n",
            ),
            hidratado = URL_HIDRATADO,
            anidro = URL_ANIDRO,
        )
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A config.toml written before the source switch still parses, and picks
    /// up the new URLs from the defaults rather than needing a hand edit on
    /// the deployed machine.
    #[test]
    fn legacy_config_still_parses() {
        let cfg: Config = toml::from_str(
            "url = \"https://cepea.org.br/br/indicador/etanol.aspx\"\n\
             output_dir = \"//Servidor/ZamOS/Alarmes/Etanol\"\n",
        )
        .unwrap();
        assert!(cfg.url_hidratado.contains("hidratado"));
        assert!(cfg.url_anidro.contains("anidro"));
        assert_eq!(cfg.timeout_secs, 30);
    }
}
