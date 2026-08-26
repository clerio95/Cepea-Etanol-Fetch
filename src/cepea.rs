//! Fetching and parsing of the weekly CEPEA/Esalq etanol indicators.
//!
//! The indicators are read from Notícias Agrícolas, which republishes the
//! CEPEA/Esalq series. The original source (cepea.org.br) sits behind a
//! Cloudflare managed challenge and answers 403 to non-browser clients.
//!
//! Each indicator lives on its own page as a sequence of `table.cot-fisicas`
//! blocks, newest first, one week per table:
//!
//! ```text
//! | Data            | R$/Litro | Variação/Semana (%) |
//! | 17 - 21/08/2026 | 2,2566   | +2,86               |
//! ```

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

fn cell_text(el: ElementRef<'_>) -> String {
    let joined = el.text().collect::<String>().replace('\u{a0}', " ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first data row of a weekly table: `[periodo, preco, variacao]`.
///
/// The header row carries `<th>` rather than `<td>`, so it yields no cells and
/// is skipped without needing to be recognised.
fn week_row(table: ElementRef<'_>, td: &Selector, tr: &Selector) -> Option<Vec<String>> {
    table.select(tr).find_map(|row| {
        let cols: Vec<String> = row.select(td).map(cell_text).collect();
        (cols.len() >= 2 && !cols[0].is_empty() && !cols[1].is_empty()).then_some(cols)
    })
}

fn extract_indicator(doc: &Html, label: &str) -> Result<Indicator> {
    let table_sel = Selector::parse("table.cot-fisicas")
        .map_err(|e| anyhow!("seletor de tabela invalido: {e}"))?;
    let tr = Selector::parse("tr").map_err(|e| anyhow!("seletor tr invalido: {e}"))?;
    let td = Selector::parse("td").map_err(|e| anyhow!("seletor td invalido: {e}"))?;

    // One table per week, newest first: [0] is the current week, [1] the previous.
    let weeks: Vec<Vec<String>> = doc
        .select(&table_sel)
        .filter_map(|t| week_row(t, &td, &tr))
        .take(2)
        .collect();

    if weeks.len() < 2 {
        bail!("{label}: menos de 2 semanas encontradas (layout da pagina mudou?)");
    }

    let cur = &weeks[0];
    let prev = &weeks[1];

    let cur_brl = to_float_brl(&cur[1])?;
    let prev_brl = to_float_brl(&prev[1])?;

    Ok(Indicator {
        periodo: cur[0].clone(),
        data: cur[0].rsplit('-').next().unwrap_or("").trim().to_string(),
        variacao_semana: cur.get(2).cloned().unwrap_or_default(),
        preco_brl: cur[1].clone(),
        prev_preco_brl: prev[1].clone(),
        delta_brl: round4(cur_brl - prev_brl),
    })
}

fn get_page(client: &reqwest::blocking::Client, url: &str) -> Result<Html> {
    let resp = client
        .get(url)
        .send()
        .with_context(|| format!("requesting {url}"))?;

    let status = resp.status();
    if !status.is_success() {
        // A bot-mitigation block looks nothing like an outage when you are
        // reading cepea.log a week later, so name it explicitly.
        let blocked = resp.headers().contains_key("cf-mitigated")
            || matches!(status.as_u16(), 403 | 429 | 503);
        if blocked {
            bail!("{url} respondeu {status} (bloqueio anti-bot, nao indisponibilidade)");
        }
        bail!("{url} respondeu {status}");
    }

    let body = resp.text().context("lendo corpo da resposta")?;
    Ok(Html::parse_document(&body))
}

/// Downloads both indicator pages and parses them. Returns a `Snapshot`; a
/// failure on a single indicator is recorded in `errors` rather than aborting,
/// but if *both* fail the whole call errors out.
pub fn fetch(url_hidratado: &str, url_anidro: &str, timeout_secs: u64) -> Result<Snapshot> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
        )
        .build()
        .context("building HTTP client")?;

    let mut errors = Vec::new();
    let fetch_one = |label: &str, url: &str, errors: &mut Vec<String>| match get_page(&client, url)
        .and_then(|doc| extract_indicator(&doc, label))
    {
        Ok(ind) => Some(ind),
        Err(e) => {
            errors.push(format!("{label}: {e:#}"));
            None
        }
    };

    let hidratado = fetch_one("Hidratado", url_hidratado, &mut errors);
    let anidro = fetch_one("Anidro", url_anidro, &mut errors);

    let snap = Snapshot {
        fetched_at: chrono::Local::now().to_rfc3339(),
        hidratado,
        anidro,
        errors,
    };

    if snap.hidratado.is_none() && snap.anidro.is_none() {
        bail!("nenhum indicador obtido: {}", snap.errors.join("; "));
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
        assert_eq!(to_float_brl("2,2566").unwrap(), 2.2566);
        assert!(to_float_brl("").is_err());
        assert!(to_float_brl("abc").is_err());
    }

    /// Mirrors the real Notícias Agrícolas markup: one table per week, newest
    /// first, header in `<th>`.
    fn sample_html() -> String {
        r#"
        <table class="cot-fisicas">
          <tr><th>Data</th><th>R$/Litro</th><th>Variação/Semana (%)</th></tr>
          <tr><td>17 - 21/08/2026</td><td>2,2566</td><td>+2,86</td></tr>
        </table>
        <table class="cot-fisicas">
          <tr><th>Data</th><th>R$/Litro</th><th>Variação/Semana (%)</th></tr>
          <tr><td>10 - 14/08/2026</td><td>2,1939</td><td>+7,24</td></tr>
        </table>
        <table class="cot-fisicas">
          <tr><th>Data</th><th>R$/Litro</th><th>Variação/Semana (%)</th></tr>
          <tr><td>03 - 07/08/2026</td><td>2,0457</td><td>+0,01</td></tr>
        </table>
        "#
        .to_string()
    }

    #[test]
    fn extracts_current_and_previous_week() {
        let doc = Html::parse_document(&sample_html());
        let h = extract_indicator(&doc, "Hidratado").unwrap();
        assert_eq!(h.periodo, "17 - 21/08/2026");
        assert_eq!(h.data, "21/08/2026");
        assert_eq!(h.preco_brl, "2,2566");
        assert_eq!(h.prev_preco_brl, "2,1939");
        assert_eq!(h.variacao_semana, "+2,86");
        assert_eq!(h.delta_brl, 0.0627);
    }

    #[test]
    fn errors_when_only_one_week_present() {
        let doc = Html::parse_document(
            r#"<table class="cot-fisicas">
                 <tr><th>Data</th><th>R$/Litro</th></tr>
                 <tr><td>17 - 21/08/2026</td><td>2,2566</td></tr>
               </table>"#,
        );
        assert!(extract_indicator(&doc, "Hidratado").is_err());
    }

    #[test]
    fn detects_change() {
        let doc = Html::parse_document(&sample_html());
        let base = Snapshot {
            fetched_at: "t0".into(),
            hidratado: Some(extract_indicator(&doc, "Hidratado").unwrap()),
            anidro: Some(extract_indicator(&doc, "Anidro").unwrap()),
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
