# CepeaFetch

Slim Rust fetcher for the CEPEA/Esalq **etanol** indicators (hidratado e anidro).
On each run it scrapes the weekly indicators, compares the values against the
last run, and writes a JSON snapshot **only when something changed**. Meant to run unattended every friday afternoon via Windows Task
Scheduler.

## Install on Windows (one-liner)

In PowerShell:

```powershell
irm https://raw.githubusercontent.com/clerio95/Cepea-Etanol-Fetch/main/install.ps1 | iex
```

This downloads the latest `cepea_fetch.exe` into `%LOCALAPPDATA%\CepeaFetch`,
creates `config.toml` there, and offers to register the weekly Task Scheduler
job. Then edit `output_dir` in that `config.toml`.

## Files (kept next to the .exe)

| File                | Purpose                                                       |
| ------------------- | ------------------------------------------------------------- |
| `config.toml`       | Settings. Auto-created with defaults on the first run.        |
| `state.json`        | Last seen indicator values (drives change detection).         |
| `<output_dir>/cepea_etanol.json` | The snapshot, overwritten whenever a change is found. |

## Configuration (`config.toml`)

```toml
url_hidratado = "https://www.noticiasagricolas.com.br/cotacoes/sucroenergetico/indicador-semanal-etanol-hidratado-cepea-esalq"
url_anidro = "https://www.noticiasagricolas.com.br/cotacoes/sucroenergetico/indicador-semanal-etanol-anidro-cepea-esalq"
output_dir = "C:/Users/voce/Documents/cepea"   # forward slashes are fine
output_file = "cepea_etanol.json"
timeout_secs = 30
```

The first run with no `config.toml` writes a template and exits without
fetching — edit `output_dir`, then run again.

Both URLs have defaults, so a `config.toml` from an earlier version (carrying a
single `url = ...` key) keeps working untouched; the stale `url` is ignored.

### Why not cepea.org.br directly?

As of August 2026 cepea.org.br sits behind a Cloudflare **managed challenge**
and answers `403` (`cf-mitigated: challenge`) to every non-browser client,
regardless of User-Agent or header set. The indicators are therefore read from
Notícias Agrícolas, which republishes the same CEPEA/Esalq weekly series —
same values, same `DD - DD/MM/YYYY` period format. If both indicators fail the
program says `bloqueio anti-bot` rather than a generic HTTP error, so the cause
is legible in `cepea.log` later.

## Output shape

```json
{
  "fetched_at": "2026-06-20T08:48:13-03:00",
  "hidratado": {
    "periodo": "15 - 19/06/2026",
    "data": "19/06/2026",
    "variacao_semana": "0,82%",
    "preco_brl": "2,2429",
    "prev_preco_brl": "2,2247",
    "delta_brl": 0.0182
  },
  "anidro": { "...": "same fields" },
  "errors": []
}
```

`hidratado`/`anidro` are `null` if that table could not be parsed; `errors`
lists any per-table problems. If *both* fail the program exits non-zero and
writes nothing.

## Building for Windows

From this Linux box, cross-compile a static-ish Windows binary (rustls means no
OpenSSL needed):

```fish
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/cepea_fetch.exe
```

(`x86_64-pc-windows-gnu` needs the MinGW-w64 linker: `sudo apt install gcc-mingw-w64-x86-64`.)
Or just build natively on the Windows machine with `cargo build --release`.

Copy `cepea_fetch.exe` to a folder of its own; it will create `config.toml`
there on first run.

## Scheduling (Windows Task Scheduler)

Create a task with a weekly trigger (friday, afternoon) and an action that runs
the exe. From PowerShell:

```powershell
schtasks /Create /SC WEEKLY /D FRI /ST 15:00 /TN "CepeaFetch" `
  /TR "C:\caminho\cepea_fetch.exe"
```

`Start in` should be the exe's folder so it finds `config.toml`. Exit code is 0
on success (including "no change") and 1 on failure, so the scheduler can flag
real errors.
