use clap::Parser;
use serde::Deserialize;
use std::fmt;
use std::process::ExitCode;

/// Uses Finnhub to grab stock information
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Stock symbol to look up
    symbol: String,

    /// finnhub.io API token
    #[arg(short, long, env = "FINNHUB_API_TOKEN", hide_env_values = true)]
    token: String,
}

#[derive(Deserialize, Debug)]
struct Stock {
    #[serde(rename = "c")]
    current: f64,

    #[serde(rename = "d")]
    change: Option<f64>,

    #[serde(rename = "dp")]
    change_percent: Option<f64>,

    #[serde(rename = "h")]
    high: f64,

    #[serde(rename = "l")]
    low: f64,

    #[serde(rename = "o")]
    open: f64,

    #[serde(rename = "pc")]
    prev_close: f64,
}

impl fmt::Display for Stock {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "Current Price: ${:.2}", self.current)?;
        writeln!(f, "Change: ${:.2}", self.change.unwrap_or_default())?;
        writeln!(
            f,
            "Percent Change: {:.2}%",
            self.change_percent.unwrap_or_default()
        )?;
        writeln!(f, "High: ${:.2}", self.high)?;
        writeln!(f, "Low: ${:.2}", self.low)?;
        writeln!(f, "Open: ${:.2}", self.open)?;
        write!(f, "Previous Close: ${:.2}", self.prev_close)
    }
}

fn quote(symbol: &str, token: &str) -> Result<Stock, reqwest::Error> {
    let url: &str = "https://finnhub.io/api/v1/quote";
    let params = [("symbol", symbol), ("token", token)];
    let client = reqwest::blocking::Client::new();

    let response = client.get(url).query(&params).send()?.error_for_status()?;

    let data = response.json::<Stock>()?;

    Ok(data)
}

fn main() -> ExitCode {
    let args = Args::parse();

    match quote(&args.symbol, &args.token) {
        // Finnhub answers unknown symbols with 200 and a null change
        Ok(stock) if stock.change.is_none() => eprintln!("no quote found for {}", args.symbol),
        Ok(stock) => {
            println!("{stock}");
            return ExitCode::SUCCESS;
        }
        // The URL contains the API token
        Err(e) => eprintln!("{}", e.without_url()),
    }

    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_quotes() {
        let json = r#"{"c":261.744,"d":-1.2,"dp":-0.456,"h":263.31,"l":260.68,"o":261.07,"pc":262.94,"t":1}"#;
        let stock: Stock = serde_json::from_str(json).unwrap();
        assert_eq!(
            stock.to_string(),
            "Current Price: $261.74\nChange: $-1.20\nPercent Change: -0.46%\nHigh: $263.31\nLow: $260.68\nOpen: $261.07\nPrevious Close: $262.94"
        );
    }

    #[test]
    fn unknown_symbol_has_no_change() {
        let json = r#"{"c":0,"d":null,"dp":null,"h":0,"l":0,"o":0,"pc":0,"t":0}"#;
        let stock: Stock = serde_json::from_str(json).unwrap();
        assert!(stock.change.is_none());
    }
}
