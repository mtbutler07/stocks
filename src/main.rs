use clap::{Parser, ValueEnum};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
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

    /// Also show the period's opening price and range
    #[arg(short, long)]
    verbose: bool,

    /// Time span to show
    #[arg(short, long, value_enum, default_value_t = Period::Day)]
    period: Period,
}

#[derive(Clone, Copy, ValueEnum)]
enum Period {
    /// Latest trading day, compared with the previous close
    #[value(name = "1d")]
    Day,
    /// Last 5 trading days
    #[value(name = "1w")]
    Week,
    /// About a month
    #[value(name = "30d")]
    Month,
}

impl Period {
    fn label(self) -> &'static str {
        match self {
            Period::Day => "1d",
            Period::Week => "1w",
            Period::Month => "30d",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Period::Day => "1 DAY",
            Period::Week => "1 WEEK",
            Period::Month => "30 DAYS",
        }
    }

    /// Bar interval and count, including the bar to compare against
    fn query(self) -> (&'static str, &'static str) {
        match self {
            // Enough for a 24-hour market plus the previous close
            Period::Day => ("5min", "300"),
            // 5 trading days of 7 hourly bars
            Period::Week => ("1h", "36"),
            Period::Month => ("1day", "22"),
        }
    }

    /// The bars to show, ending with the one to compare against
    fn select(self, bars: &[Bar]) -> &[Bar] {
        match self {
            Period::Day => {
                let today = bars.iter().take_while(|b| b.date() == bars[0].date());
                bars.get(..=today.count()).unwrap_or_default()
            }
            Period::Week | Period::Month => bars,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Bar {
    datetime: String,
    #[serde(deserialize_with = "number", serialize_with = "text")]
    open: f64,
    #[serde(deserialize_with = "number", serialize_with = "text")]
    high: f64,
    #[serde(deserialize_with = "number", serialize_with = "text")]
    low: f64,
    #[serde(deserialize_with = "number", serialize_with = "text")]
    close: f64,
}

impl Bar {
    fn date(&self) -> Option<&str> {
        self.datetime.split(' ').next()
    }
}

/// Twelve Data sends prices as strings
fn number<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    String::deserialize(d)?.parse().map_err(de::Error::custom)
}

fn text<S: Serializer>(n: &f64, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(n)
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

fn fetch(symbols: &[String], token: &str, period: Period) -> Result<Response, reqwest::Error> {
    let (interval, count) = period.query();
    reqwest::blocking::Client::new()
        .get("https://api.twelvedata.com/time_series")
        .header("Authorization", format!("apikey {token}"))
        .query(&[
            ("symbol", symbols.join(",").as_str()),
            ("interval", interval),
            ("outputsize", count),
        ])
        .send()?
        .json()
}

fn lookup(
    symbols: &[String],
    token: &str,
    period: Period,
) -> Result<HashMap<String, Series>, String> {
    if symbols.is_empty() {
        return Ok(HashMap::new());
    }
    let response = fetch(symbols, token, period).map_err(|e| e.without_url().to_string())?;
    match response {
        Response::Many(results) => Ok(results),
        Response::One(Series::Error { code: 404, .. }) => Ok(HashMap::new()),
        Response::One(Series::Error { code, message }) => Err(describe(code, &message).to_string()),
        Response::One(series) if symbols.len() == 1 => {
            Ok(HashMap::from([(symbols[0].clone(), series)]))
        }
        Response::One(_) => Err("unexpected response from Twelve Data".to_string()),
    }
}

/// How long saved prices are used without asking the API again
const FRESH: Duration = Duration::from_secs(60);

fn cache_path(symbol: &str, period: Period) -> Option<PathBuf> {
    // Symbols can contain slashes, such as BTC/USD
    let name: String = symbol
        .chars()
        .map(|c| match c {
            _ if c.is_ascii_alphanumeric() => c.to_string(),
            _ => format!("_{:02x}", c as u32),
        })
        .collect();
    let file = format!("{name}-{}.json", period.label());
    Some(env::home_dir()?.join(".cache/stocks").join(file))
}

fn load(symbol: &str, period: Period) -> Option<(Duration, Vec<Bar>)> {
    let path = cache_path(symbol, period)?;
    let age = fs::metadata(&path).ok()?.modified().ok()?.elapsed().ok()?;
    let bars = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    Some((age, bars))
}

/// Best effort: without a cache, the next run just asks the API again
fn save(symbol: &str, period: Period, bars: &[Bar]) -> Option<()> {
    let path = cache_path(symbol, period)?;
    fs::create_dir_all(path.parent()?).ok()?;
    fs::write(path, serde_json::to_string(bars).ok()?).ok()
}

fn ago(age: Duration) -> String {
    match age.as_secs() / 60 {
        m @ 0..60 => format!("{} min ago", m.max(1)),
        m @ 60..1440 => format!("{}h ago", m / 60),
        m => format!("{}d ago", m / 1440),
    }
}

/// Short versions of the API's wordier errors
fn describe(code: u16, message: &str) -> &str {
    match code {
        401 => "invalid Twelve Data API key",
        429 if message.contains("minute") => {
            "rate limit reached, wait a minute (free plan: 8 symbols per minute)"
        }
        429 => "Twelve Data API limit reached",
        _ => message,
    }
}

const RED: &str = "31";
const GREEN: &str = "32";
const BOLD: &str = "1";
const DIM: &str = "2";

fn paint(text: &str, style: &str, color: bool) -> String {
    if color && !text.is_empty() {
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

fn header(width: usize, period: Period, color: bool) -> String {
    let text = format!(
        "{:width$}  {:>9}  {:>9}  {:7}   {}",
        "",
        "PRICE",
        "CHANGE",
        "",
        period.title()
    );
    paint(&text, DIM, color)
}

fn row(symbol: &str, width: usize, bars: &[Bar], verbose: bool, color: bool) -> Option<String> {
    let [shown @ .., prev] = bars else {
        return None;
    };
    let (now, first) = (shown.first()?, shown.last()?);
    let change = now.close - prev.close;
    let (arrow, style) = if change < 0.0 {
        ('▼', RED)
    } else {
        ('▲', GREEN)
    };
    let (above, below) = chart(bars, color);
    let top = format!(
        "{}  {:>9.2}  {}   {above}",
        paint(&format!("{symbol:<width$}"), BOLD, color),
        now.close,
        paint(
            &format!(
                "{arrow} {:>7.2}  {:>6.2}%",
                change.abs(),
                change / prev.close * 100.0
            ),
            style,
            color
        ),
    );

    let details = if verbose {
        let low = shown.iter().map(|b| b.low).fold(f64::MAX, f64::min);
        let high = shown.iter().map(|b| b.high).fold(f64::MIN, f64::max);
        format!("  open {:.2}  range {low:.2}–{high:.2}", first.open)
    } else {
        String::new()
    };
    // Columns before the chart
    let left = width + 34;
    let len = details.chars().count();
    let details = paint(&details, DIM, color);
    let bottom = if len < left {
        format!("{details}{:1$}{below}", "", left - len)
    } else {
        format!("{:left$}{below}\n{details}", "")
    };
    Some(format!("{top}\n{bottom}").trim_end().to_string())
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

    let period = args.period;
    let mut saved: HashMap<&String, (Duration, Vec<Bar>)> = symbols
        .iter()
        .filter_map(|s| Some((s, load(s, period)?)))
        .collect();
    let needed: Vec<String> = symbols
        .iter()
        .filter(|s| saved.get(s).is_none_or(|(age, _)| *age >= FRESH))
        .cloned()
        .collect();
    let (mut results, failure) = match lookup(&needed, &args.token, period) {
        Ok(results) => (results, None),
        Err(reason) => (HashMap::new(), Some(reason)),
    };

    let width = symbols.iter().map(String::len).max().unwrap_or(0).max(4);
    let color = io::stdout().is_terminal();
    let mut status = ExitCode::SUCCESS;
    let mut first = true;
    let mut oldest = None;
    let mut unavailable = Vec::new();

    for symbol in &symbols {
        let bars = match (results.remove(symbol), saved.remove(symbol)) {
            (Some(Series::Bars { values }), _) => {
                save(symbol, period, &values);
                Ok(values)
            }
            (Some(Series::Error { code, message }), _) if code != 404 => {
                Err(format!("{symbol}: {}", describe(code, &message)))
            }
            (None, Some((age, bars))) if age < FRESH || failure.is_some() => {
                if age >= FRESH {
                    oldest = oldest.max(Some(age));
                }
                Ok(bars)
            }
            _ if failure.is_some() => {
                unavailable.push(symbol.as_str());
                continue;
            }
            _ => Err(format!("no quote found for {symbol}")),
        };
        let text = bars.and_then(|bars| {
            row(symbol, width, period.select(&bars), args.verbose, color)
                .ok_or_else(|| format!("not enough history for {symbol}"))
        });
        match text {
            Ok(text) => {
                let before = if first {
                    header(width, period, color)
                } else {
                    String::new()
                };
                println!("{before}\n{text}");
                first = false;
            }
            Err(e) => {
                eprintln!("{e}");
                status = ExitCode::FAILURE;
            }
        }
    }

    if let Some(reason) = failure {
        match oldest {
            Some(age) => eprintln!("{reason}\nshowing saved prices from {}", ago(age)),
            None => eprintln!("{reason}"),
        }
        if !unavailable.is_empty() && unavailable.len() < symbols.len() {
            eprintln!("no saved prices for {}", unavailable.join(", "));
        }
        status = ExitCode::FAILURE;
    }

    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(closes: &[f64]) -> Vec<Bar> {
        let bar = |&close| Bar {
            datetime: String::new(),
            open: close,
            high: close,
            low: close,
            close,
        };
        closes.iter().map(bar).collect()
    }

    #[test]
    fn parses_single_batch_and_error_responses() {
        let one = r#"{"meta":{},"values":[{"datetime":"2026-12-23","open":"1","high":"2","low":"0.5","close":"1.5"}],"status":"ok"}"#;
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
    fn shortens_rate_limit_errors() {
        let minute =
            "You have run out of API credits for the current minute. 15 API credits were used";
        assert!(describe(429, minute).starts_with("rate limit reached"));
        assert_eq!(
            describe(429, "for the day"),
            "Twelve Data API limit reached"
        );
        assert_eq!(describe(500, "oops"), "oops");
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
        let text = row("MSFT", 4, &falling, false, false).unwrap();
        let (top, bottom) = text.split_once('\n').unwrap();
        assert_eq!(top, "MSFT      99.00  ▼    1.00   -1.00%   ⡀");
        assert!(bottom.starts_with(&format!("{:38}⠈", "")));
        assert!(row("NEW", 4, &bars(&[99.0]), false, false).is_none());

        // Nothing below the line means no second line, even in color
        let rising = bars(&[100.0, 99.0]);
        assert_eq!(
            row("MSFT", 4, &rising, false, true)
                .unwrap()
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn puts_details_beside_the_lower_chart_when_they_fit() {
        let text = row("A", 4, &bars(&[120.0, 130.0, 90.0, 100.0]), true, false).unwrap();
        let (top, bottom) = text.split_once('\n').unwrap();
        assert!(top.contains("▲   20.00   20.00%"));
        assert!(bottom.starts_with("  open 90.00  range 90.00–130.00      "));
        assert_eq!(bottom.lines().count(), 1);

        let long = row("BRK.A", 5, &bars(&[700_000.0, 700_001.0]), true, false).unwrap();
        assert!(long.ends_with("\n  open 700000.00  range 700000.00–700000.00"));
    }

    #[test]
    fn day_stops_at_the_previous_close() {
        let mut bars = bars(&[4.0, 3.0, 2.0, 1.0]);
        for (bar, time) in bars
            .iter_mut()
            .zip(["23 09:35", "23 09:30", "22 15:55", "22 15:50"])
        {
            bar.datetime = format!("2026-12-{time}:00");
        }
        assert_eq!(Period::Day.select(&bars).last().unwrap().close, 2.0);
        assert!(Period::Day.select(&bars[..2]).is_empty());
        assert!(Period::Day.select(&[]).is_empty());
    }

    #[test]
    fn saved_bars_survive_a_round_trip() {
        let json = serde_json::to_string(&bars(&[342.42999])).unwrap();
        let loaded: Vec<Bar> = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded[0].close, 342.42999);
    }

    #[test]
    fn cache_files_stay_in_the_cache_folder() {
        let path = cache_path("../BTC/USD", Period::Day).unwrap();
        assert!(path.ends_with(".cache/stocks/_2e_2e_2fBTC_2fUSD-1d.json"));
    }

    #[test]
    fn describes_ages() {
        let ages = [30, 200, 7200, 200_000].map(|s| ago(Duration::from_secs(s)));
        assert_eq!(ages, ["1 min ago", "3 min ago", "2h ago", "2d ago"]);
    }
}
