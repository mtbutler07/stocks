use clap::Parser;
use serde::{Deserialize, Deserializer, de};
use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::{env, fs};

/// Shows stock quotes and a one-month price chart using Twelve Data
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Stock symbols to look up [default: those listed in ~/.stocksrc]
    #[arg(value_delimiter = ',')]
    symbols: Vec<String>,

    /// twelvedata.com API key
    #[arg(short, long, env = "TWELVE_DATA_API_KEY", hide_env_values = true)]
    token: String,

    /// Also show the day's open, high, low and previous close
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Deserialize)]
struct Bar {
    #[serde(deserialize_with = "number")]
    open: f64,
    #[serde(deserialize_with = "number")]
    high: f64,
    #[serde(deserialize_with = "number")]
    low: f64,
    #[serde(deserialize_with = "number")]
    close: f64,
}

/// Twelve Data sends prices as strings
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    String::deserialize(d)?.parse().map_err(de::Error::custom)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Series {
    /// Daily bars, newest first
    Bars {
        values: Vec<Bar>,
    },
    Error {
        code: u16,
        message: String,
    },
}

/// The API only keys results by symbol when asked for more than one
#[derive(Deserialize)]
#[serde(untagged)]
enum Response {
    One(Series),
    Many(HashMap<String, Series>),
}

fn fetch(symbols: &[String], token: &str) -> Result<Response, reqwest::Error> {
    reqwest::blocking::Client::new()
        .get("https://api.twelvedata.com/time_series")
        .header("Authorization", format!("apikey {token}"))
        .query(&[
            ("symbol", symbols.join(",").as_str()),
            ("interval", "1day"),
            ("outputsize", "22"),
        ])
        .send()?
        .json()
}

const RED: &str = "31";
const GREEN: &str = "32";

fn paint(text: &str, style: &str, color: bool) -> String {
    if color {
        format!("\x1b[{style}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

/// Closes relative to the oldest one, as two lines of Braille: above it, then below it
fn chart(bars: &[Bar], color: bool) -> (String, String) {
    const CELLS: usize = 24;
    // Braille dot bits for the left and right columns, top to bottom
    const DOTS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

    let closes: Vec<f64> = bars.iter().rev().map(|b| b.close).collect();
    let last = closes.len() - 1;
    let changes: Vec<f64> = (0..CELLS * 2)
        .map(|x| {
            let pos = (x * last) as f64 / (CELLS * 2 - 1) as f64;
            let i = (pos as usize).min(last - 1);
            closes[i] + (closes[i + 1] - closes[i]) * (pos - i as f64) - closes[0]
        })
        .collect();
    let max = changes.iter().fold(0.0, |m: f64, c| m.max(c.abs()));

    let (mut above, mut below) = ([0u8; CELLS], [0u8; CELLS]);
    for (x, change) in changes.iter().enumerate() {
        // A flat series gives NaN, which casts to 0
        let height = ((change.abs() / max * 4.0).round() as usize).max(1);
        for y in 0..height {
            if *change >= 0.0 {
                above[x / 2] |= DOTS[x % 2][3 - y];
            } else {
                below[x / 2] |= DOTS[x % 2][y];
            }
        }
    }

    let draw = |cells: [u8; CELLS], style| {
        let text: String = cells
            .iter()
            .map(|&bits| match bits {
                0 => ' ',
                _ => char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' '),
            })
            .collect();
        paint(text.trim_end(), style, color)
    };
    (draw(above, GREEN), draw(below, RED))
}

fn row(symbol: &str, width: usize, bars: &[Bar], color: bool) -> Option<String> {
    let [now, prev, ..] = bars else { return None };
    let change = now.close - prev.close;
    let (arrow, style) = if change < 0.0 {
        ('▼', RED)
    } else {
        ('▲', GREEN)
    };
    let change_text = format!(
        "{arrow} {:>7.2}  {:>6.2}%",
        change.abs(),
        change / prev.close * 100.0
    );
    let (above, below) = chart(bars, color);
    let price = format!("${:.2}", now.close);
    let indent = width + price.len().max(9) + change_text.chars().count() + 6;
    let lines = format!(
        "{symbol:<width$}  {price:>9}  {}  {above}\n{:indent$}{below}",
        paint(&change_text, style, color),
        ""
    );
    Some(lines.trim_end().to_string())
}

fn details(width: usize, bars: &[Bar]) -> Option<String> {
    let [now, prev, ..] = bars else { return None };
    Some(format!(
        "{:width$}  open ${:.2}  high ${:.2}  low ${:.2}  prev close ${:.2}",
        "", now.open, now.high, now.low, prev.close
    ))
}

/// Symbols separated by whitespace or commas, with # comments
fn parse_symbols(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split('#').next())
        .flat_map(|line| line.split([' ', '\t', ',']))
        .map(String::from)
        .collect()
}

fn saved_symbols() -> io::Result<Vec<String>> {
    let path = env::home_dir().unwrap_or_default().join(".stocksrc");
    match fs::read_to_string(path) {
        Ok(text) => Ok(parse_symbols(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn main() -> ExitCode {
    let mut args = Args::parse();
    if args.symbols.is_empty() {
        args.symbols = match saved_symbols() {
            Ok(symbols) => symbols,
            Err(e) => {
                eprintln!("could not read ~/.stocksrc: {e}");
                return ExitCode::FAILURE;
            }
        };
    }
    let mut seen = HashSet::new();
    let symbols: Vec<String> = args
        .symbols
        .iter()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect();
    if symbols.is_empty() {
        eprintln!("no symbols given: pass some, or list them in ~/.stocksrc");
        return ExitCode::FAILURE;
    }

    let mut results = match fetch(&symbols, &args.token) {
        Ok(Response::Many(results)) => results,
        Ok(Response::One(series)) if symbols.len() == 1 => {
            HashMap::from([(symbols[0].clone(), series)])
        }
        Ok(Response::One(Series::Error { message, .. })) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
        Ok(Response::One(_)) => {
            eprintln!("unexpected response from Twelve Data");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("{}", e.without_url());
            return ExitCode::FAILURE;
        }
    };

    let width = symbols.iter().map(String::len).max().unwrap_or(0);
    let color = io::stdout().is_terminal();
    let mut status = ExitCode::SUCCESS;

    for symbol in &symbols {
        let error = match results.remove(symbol) {
            Some(Series::Bars { values }) => match row(symbol, width, &values, color) {
                Some(line) => {
                    println!("{line}");
                    if args.verbose {
                        println!("{}", details(width, &values).unwrap_or_default());
                    }
                    continue;
                }
                None => format!("not enough history for {symbol}"),
            },
            Some(Series::Error { code, message }) if code != 404 => format!("{symbol}: {message}"),
            _ => format!("no quote found for {symbol}"),
        };
        eprintln!("{error}");
        status = ExitCode::FAILURE;
    }

    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(closes: &[f64]) -> Vec<Bar> {
        let bar = |&close| Bar {
            open: close,
            high: close,
            low: close,
            close,
        };
        closes.iter().map(bar).collect()
    }

    #[test]
    fn parses_single_batch_and_error_responses() {
        let one = r#"{"meta":{},"values":[{"open":"1","high":"2","low":"0.5","close":"1.5"}],"status":"ok"}"#;
        let Response::One(Series::Bars { values }) = serde_json::from_str(one).unwrap() else {
            panic!("expected bars");
        };
        assert_eq!(values[0].close, 1.5);

        let error = r#"{"code":404,"message":"not found","status":"error"}"#;
        assert!(matches!(
            serde_json::from_str(error).unwrap(),
            Response::One(Series::Error { code: 404, .. })
        ));

        let many = format!(r#"{{"A":{one},"B":{error}}}"#);
        let Response::Many(map) = serde_json::from_str(&many).unwrap() else {
            panic!("expected a map");
        };
        assert!(matches!(map["A"], Series::Bars { .. }));
        assert!(matches!(map["B"], Series::Error { .. }));
    }

    #[test]
    fn charts_prices_above_and_below_the_oldest_close() {
        let (above, below) = chart(&bars(&[110.0, 100.0]), false);
        assert!(above.starts_with('⣀') && above.ends_with('⣿'));
        assert_eq!(below, "");

        let (above, below) = chart(&bars(&[90.0, 100.0]), false);
        assert_eq!(above, "⡀");
        assert!(below.starts_with('⠈') && below.ends_with('⣿'));

        let flat = chart(&bars(&[5.0, 5.0]), true);
        assert_eq!(flat.0, format!("\x1b[32m{}\x1b[0m", "⣀".repeat(24)));
    }

    #[test]
    fn parses_symbol_files() {
        let mut symbols = parse_symbols("# mine\nNVDA\n\n AAPL, MU # chips\r\n");
        symbols.retain(|s| !s.is_empty());
        assert_eq!(symbols, ["NVDA", "AAPL", "MU"]);
    }

    #[test]
    fn formats_rows() {
        let falling = bars(&[99.0, 100.0]);
        let text = row("MSFT", 4, &falling, false).unwrap();
        let (top, bottom) = text.split_once('\n').unwrap();
        assert_eq!(top, "MSFT     $99.00  ▼    1.00   -1.00%  ⡀");
        assert!(bottom.starts_with(&format!("{:37}⠈", "")));
        assert_eq!(
            details(4, &falling).unwrap(),
            "      open $99.00  high $99.00  low $99.00  prev close $100.00"
        );
        assert!(row("NEW", 3, &bars(&[99.0]), false).is_none());
    }
}
