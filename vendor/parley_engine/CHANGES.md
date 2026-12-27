# Changes from parley_engine 0.12.0

An unmodified copy of [parley_engine 0.12.0](https://github.com/linebender/parley) (Apache-2.0 OR MIT), apart from this:

- `src/analysis.rs` checks the feature `complex-scripts-dictionaries` where it checked `complex-scripts`, and
  `Cargo.toml` declares it. Slint always turns `complex-scripts` on, which links about 3 MB of word dictionaries for
  Thai, Lao, Khmer, Burmese, Chinese and Japanese. DriveScope's own text is English and its lists cut long names
  instead of wrapping them, so the dictionaries are left out. Text in those scripts is still drawn; it only wraps
  between characters instead of between words.

To take a newer version, copy it here and make the same two edits. `[patch.crates-io]` in the root `Cargo.toml` points here.
