use clap::{Arg, Command};
use serde::Deserialize;
use std::fmt;

#[derive(Deserialize, Debug)]
struct Stock {
    #[serde(rename = "c")]
    current: f32,

    #[serde(rename = "d")]
    change: f32,

    #[serde(rename = "dp")]
    change_percent: f32,

    #[serde(rename = "h")]
    high: f32,

    #[serde(rename = "l")]
    low: f32,

    #[serde(rename = "o")]
    open: f32,

    #[serde(rename = "pc")]
    prev_close: f32,
}

impl fmt::Display for Stock {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "
            Current Price: ${}
            Change: ${}
            Percent Change: {}%,
            High: ${}
            Low: ${}
            Open: ${}
            Previous Close: ${}",
            self.current,
            self.change,
            self.change_percent,
            self.high,
            self.low,
            self.open,
            self.prev_close
        )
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

fn main() {
    let matches = Command::new("stocks")
        .version("0.1.0")
        .author("Marcus Butler <mtbutler07@gmail.com>")
        .about("Uses Finnhub to grab stock information")
        .arg(
            Arg::new("symbol")
                .index(1)
                .required(true)
                .help("Stock Symbol To Lookup"),
        )
        .arg(
            Arg::new("token")
                .short('t')
                .long("token")
                .env("FINNHUB_API_TOKEN")
                .required(true)
                .help("finnhub.io API Token"),
        )
        .get_matches();

    let symbol: &str = matches.get_one::<String>("symbol").unwrap();
    let token: &str = matches.get_one::<String>("token").unwrap();

    match quote(symbol, token) {
        Ok(data) => println!("{}", data),
        // The URL contains the API token
        Err(e) => eprintln!("{}", e.without_url()),
    }
}
