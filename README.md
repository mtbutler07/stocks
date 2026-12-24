# Stocks

A small command-line tool, written in Rust, that prints stock quotes with a small price chart using [Twelve Data](https://twelvedata.com/).

## Install

Requires [Rust](https://rustup.rs/) 1.88 or newer.

```sh
cargo install --git https://github.com/mtbutler07/stocks --locked
```

Or, from a local clone:

```sh
cargo install --path . --locked
```

## Usage

Get a free API key from [Twelve Data](https://twelvedata.com/pricing) and export it:

```sh
export TWELVE_DATA_API_KEY=your_key
```

Then look up one or more symbols:

```console
$ stocks CRWV NVDA AAPL
          PRICE     CHANGE            1 DAY
CRWV      55.72  ▲    3.43    6.56%   ⡀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣠⣴⣶⣶⣶⣶⣾⣿⣿⣿⣿⣶⣾
                                      ⠈

NVDA     140.72  ▲    5.81    4.31%   ⡀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣠⣤⣶⣶⣶⣶⣶⣶⣶⣶⣶⣶⣿
                                      ⠈

AAPL     342.34  ▲    0.79    0.23%   ⣀⣤⣄ ⢀    ⢀⣀⣀⣀⣠⣤⣴⣶⣿⣿⣶⣤⣤⣦⣤
                                         ⠉⠁⠙⠉⠉⠉⠁
```

The chart rises above the line when the price is higher than at the start of the period and dips below when it's lower, scaled to that stock's biggest move. In a terminal, those parts are green and red.

Use `-p` to change the period, which applies to both the change and the chart:

| Option | Covers |
|---|---|
| `-p 1d` (default) | the latest trading day, compared with the previous close |
| `-p 1w` | the last 5 trading days |
| `-p 30d` | about a month |

`1d` and `1w` use intraday prices, which can differ from the official close by a few cents.

Add `-v` to also show the period's opening price and its low–high range:

```console
$ stocks -v CRWV NVDA
          PRICE     CHANGE            1 DAY
CRWV      55.72  ▲    3.43    6.56%   ⡀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣠⣴⣶⣶⣶⣶⣾⣿⣿⣿⣿⣶⣾
  open 51.88  range 50.88–56.26       ⠈

NVDA     140.72  ▲    5.81    4.31%   ⡀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣀⣠⣤⣶⣶⣶⣶⣶⣶⣶⣶⣶⣶⣿
  open 133.91  range 133.61–141.15    ⠈
```

To look up the same symbols every time, list them in `~/.stocksrc` and run `stocks` on its own:

```
# one per line, or separated by spaces or commas
CRWV
NVDA
```

Symbols you pass on the command line are used instead of the file.

The free Twelve Data plan allows 8 symbols per minute. To stretch that, prices are saved in `~/.cache/stocks` and reused for one minute. If a lookup fails, older saved prices are shown with a note saying how old they are.

You can also pass the key with `--token`, but it will end up in your shell history.

If any lookup fails, `stocks` prints the error to stderr and exits with a non-zero status. Run `stocks --help` for all options.
