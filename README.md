# Stocks

A small command-line tool, written in Rust, that prints the current quote for a stock symbol using [Finnhub](https://finnhub.io/).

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

Get a free API token from [Finnhub](https://finnhub.io/) and export it:

```sh
export FINNHUB_API_TOKEN=your_token
```

Then look up a symbol:

```console
$ stocks AAPL
Current Price: $342.43
Change: $0.89
Percent Change: 0.26%
High: $343.11
Low: $340.38
Open: $342.47
Previous Close: $341.54
```

You can also pass the token with `--token`, but it will end up in your shell history.

If the lookup fails, `stocks` prints the error to stderr and exits with a non-zero status. Run `stocks --help` for all options.
