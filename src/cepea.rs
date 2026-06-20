//! Fetching and parsing of the CEPEA/Esalq etanol indicator tables.
//!
//! Mirrors the logic of the ZamOS `mercado._cepea` Python module: two tables,
//! `imagenet-indicador1` (hidratado) and `imagenet-indicador2` (anidro), each
//! holding the current week on the first row and the previous week on the
//! second.

use anyhow::{anyhow, bail, Context, Result};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};

/// One etanol indicator (hidratado or anidro).
///
/// `PartialEq` deliberately drives change detection, so it covers exactly the
/// fields that define a meaningful update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Indicator {
    pub periodo: String,
    pub data: String,
    pub variacao_semana: String,
    pub preco_brl: String,
    pub prev_preco_brl: String,
    pub delta_brl: f64,
}

/// Full scrape result. `fetched_at` is excluded from change comparisons.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub fetched_at: String,
    pub hidratado: Option<Indicator>,
    pub anidro: Option<Indicator>,
    pub errors: Vec<String>,
}

impl Snapshot {
    /// True when the indicator values differ from `other` (timestamp ignored).
    pub fn differs_from(&self, other: &Snapshot) -> bool {
        self.hidratado != other.hidratado || self.anidro != other.anidro
    }
}

/// Rounds to 4 decimals to avoid binary-float noise in the JSON output.
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn to_float_brl(raw: &str) -> Result<f64> {
    let text = raw
        .replace('\u{a0}', " ")
        .trim()
        .replace('.', "")
        .replace(',', ".");
    if text.is_empty() {
        bail!("valor vazio");
    }
    text.parse::<f64>()
        .with_context(|| format!("valor invalido: {raw:?}"))
}

/// Direct element children of `el` with the given tag name.
fn child_elements<'a>(el: ElementRef<'a>, name: &str) -> Vec<ElementRef<'a>> {
    el.children()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == name)
        .collect()
}

fn cell_text(el: ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .replace('\u{a0}', " ")
        .trim()
        .to_string()
}

fn cols_from_row(row: ElementRef<'_>, table_id: &str) -> Result<Vec<String>> {
    let cols: Vec<String> = child_elements(row, "td")
        .into_iter()
        .map(cell_text)
        .collect();
    if cols.len() < 2 {
        bail!("linha sem colunas suficientes em {table_id}");
    }
    Ok(cols)
}

fn extract_indicator(doc: &Html, table_id: &str) -> Result<Indicator> {
    let selector = Selector::parse(&format!("table#{table_id}"))
        .map_err(|e| anyhow!("seletor invalido para {table_id}: {e}"))?;
    let table = doc
        .select(&selector)
        .next()
        .ok_or_else(|| anyhow!("tabela {table_id} nao encontrada"))?;

    let tbody = child_elements(table, "tbody")
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("tabela {table_id} sem tbody"))?;

    let rows = child_elements(tbody, "tr");
    if rows.len() < 2 {
        bail!("tabela {table_id} tem menos de 2 linhas");
    }

    let cur = cols_from_row(rows[0], table_id)?;
    let prev = cols_from_row(rows[1], table_id)?;

    let cur_brl = to_float_brl(&cur[1])?;
    let prev_brl = to_float_brl(&prev[1])?;

    Ok(Indicator {
        periodo: cur[0].clone(),
        data: cur[0].rsplit('-').next().unwrap_or("").trim().to_string(),
        variacao_semana: cur.get(3).cloned().unwrap_or_default(),
        preco_brl: cur[1].clone(),
        prev_preco_brl: prev[1].clone(),
        delta_brl: round4(cur_brl - prev_brl),
    })
}

/// Downloads the page and parses both indicators. Returns a `Snapshot`; a
/// failure on a single table is recorded in `errors` rather than aborting,
/// but if *both* tables fail the whole call errors out.
pub fn fetch(url: &str, timeout_secs: u64) -> Result<Snapshot> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent("Mozilla/5.0")
        .build()
        .context("building HTTP client")?;

    let resp = client
        .get(url)
        .send()
        .with_context(|| format!("requesting {url}"))?
        .error_for_status()
        .context("CEPEA respondeu com erro HTTP")?;
    let body = resp.text().context("lendo corpo da resposta")?;

    let doc = Html::parse_document(&body);

    let mut snap = Snapshot {
        fetched_at: chrono::Local::now().to_rfc3339(),
        hidratado: None,
        anidro: None,
        errors: Vec::new(),
    };

    match extract_indicator(&doc, "imagenet-indicador1") {
        Ok(ind) => snap.hidratado = Some(ind),
        Err(e) => snap.errors.push(format!("Hidratado: {e}")),
    }
    match extract_indicator(&doc, "imagenet-indicador2") {
        Ok(ind) => snap.anidro = Some(ind),
        Err(e) => snap.errors.push(format!("Anidro: {e}")),
    }

    if snap.hidratado.is_none() && snap.anidro.is_none() {
        bail!("CEPEA indisponivel no momento: {}", snap.errors.join("; "));
    }

    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brl_values() {
        assert_eq!(to_float_brl("1.234,56").unwrap(), 1234.56);
        assert_eq!(to_float_brl(" 3,90 ").unwrap(), 3.90);
        assert!(to_float_brl("").is_err());
        assert!(to_float_brl("abc").is_err());
    }

    fn sample_html() -> String {
        // Minimal stand-in for the two CEPEA tables.
        r#"
        <table id="imagenet-indicador1"><tbody>
          <tr><td>13/06 - 13/06/2026</td><td>3.250,40</td><td>x</td><td>0,5%</td></tr>
          <tr><td>06/06 - 06/06/2026</td><td>3.200,00</td><td>x</td><td>-0,2%</td></tr>
        </tbody></table>
        <table id="imagenet-indicador2"><tbody>
          <tr><td>13/06 - 13/06/2026</td><td>3.500,00</td><td>x</td><td>1,0%</td></tr>
          <tr><td>06/06 - 06/06/2026</td><td>3.450,00</td><td>x</td><td>0,1%</td></tr>
        </tbody></table>
        "#
        .to_string()
    }

    #[test]
    fn extracts_both_indicators() {
        let doc = Html::parse_document(&sample_html());
        let h = extract_indicator(&doc, "imagenet-indicador1").unwrap();
        assert_eq!(h.preco_brl, "3.250,40");
        assert_eq!(h.prev_preco_brl, "3.200,00");
        assert_eq!(h.data, "13/06/2026");
        assert_eq!(h.variacao_semana, "0,5%");
        assert_eq!(h.delta_brl, 50.4);

        let a = extract_indicator(&doc, "imagenet-indicador2").unwrap();
        assert_eq!(a.preco_brl, "3.500,00");
    }

    #[test]
    fn detects_change() {
        let doc = Html::parse_document(&sample_html());
        let base = Snapshot {
            fetched_at: "t0".into(),
            hidratado: Some(extract_indicator(&doc, "imagenet-indicador1").unwrap()),
            anidro: Some(extract_indicator(&doc, "imagenet-indicador2").unwrap()),
            errors: vec![],
        };
        // Same values, different timestamp -> no change.
        let mut same = base.clone();
        same.fetched_at = "t1".into();
        assert!(!base.differs_from(&same));

        // Different price -> change.
        let mut changed = base.clone();
        changed.hidratado.as_mut().unwrap().preco_brl = "9.999,99".into();
        assert!(base.differs_from(&changed));
    }
}
