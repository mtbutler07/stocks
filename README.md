# Stocks

A small command-line tool, written in Rust, that prints stock quotes with a one-month price chart using [Twelve Data](https://twelvedata.com/).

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
CRWV     $55.74  ▲    3.47    6.64%  ⡀    ⣀⣠⣴⣄         ⢀⣠⣶⣶⣤⣶
                                     ⠈⠻⠿⠛⠉    ⠉⠙⠋⠉⠛⠿⣿⡿⠟⠁
NVDA    $140.81  ▲    5.88    4.36%  ⡀
                                     ⠈⠉⠉⠉⠉⠉⠉⠉⠙⠻⠿⠿⠿⠿⠿⢿⣿⣿⡿⠛⠛⠛⠻⠛
AAPL    $342.43  ▲    0.89    0.26%  ⣀⣀⣀⣤⣀⣀⣀⡀  ⣀⣀⣀
                                            ⠈⠉⠉   ⠉⠛⠻⢿⣿⣿⡿⠛⠉⠉⠉
```

The chart covers about a month of daily closes. It rises above the line when the price is higher than at the start and dips below when it's lower, scaled to that stock's biggest move. In a terminal, those parts are green and red.

Add `-v` to also show the day's open, high, low and previous close:

```console
$ stocks -v CRWV
CRWV     $55.74  ▲    3.47    6.64%  ⡀    ⣀⣠⣴⣄         ⢀⣠⣶⣶⣤⣶
                                     ⠈⠻⠿⠛⠉    ⠉⠙⠋⠉⠛⠿⣿⡿⠟⠁
      open $51.88  high $56.26  low $50.88  prev close $52.27
```

To look up the same symbols every time, list them in `~/.stocksrc` and run `stocks` on its own:

```
# one per line, or separated by spaces or commas
CRWV
NVDA
```

Symbols you pass on the command line are used instead of the file.

The free Twelve Data plan allows 8 symbols per minute.

You can also pass the key with `--token`, but it will end up in your shell history.

If any lookup fails, `stocks` prints the error to stderr and exits with a non-zero status. Run `stocks --help` for all options.
