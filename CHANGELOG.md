# Changelog

All notable changes to this project will be documented in this file.

## [0.3.0] - unreleased

### Added
- `completions <SHELL>` subcommand for generating shell completion scripts.
- `--hotspot <X> <Y>` argument on the `png-to-cur` subcommand.
- `--greyscale` flag on every conversion subcommand: explicitly opt in to the built-in 256-shade greyscale palette instead of relying on an implicit fallback when `--pal-path` was omitted. May also be combined with `--pal-path` to request the palette file but fall back to greyscale (with a warning) if it cannot be read.
- Structured `IronImageError` type (`Io`, `Palpngrs`, `InvalidInput`) with `Display`, `std::error::Error` and `From` impls. Errors from `palpngrs` are now propagated as a typed variant instead of being collapsed into `std::io::Error::other`, so callers can `match` on the underlying cause.
- `FileKind { Img, Cur }` enum with a `header_len(self) -> u16` method. `img_file_to_png` now dispatches on this typed tag (`match kind { FileKind::Cur => …, FileKind::Img => … }`) instead of comparing a `header_len: u16` parameter to a magic constant.
- CLI parsing tests covering the subcommand layout: positive parses for `cur-to-png`, `png-to-cur` (with `--hotspot X Y`) and `completions`, missing-required-argument cases (missing `--hotspot`, missing `OUTPUT` positional), per-subcommand flag scoping (`--use-transparency` is rejected on `png-to-img`), and a regression guard against the legacy `--mode` flag.
- `Cargo.toml` package metadata required for publishing: `description`, `license = "MIT"` (matching the existing `LICENSE` file), `repository`, `readme`, `keywords`, `categories` and `rust-version = "1.85"` (the MSRV implied by `edition = "2024"` and matching `palpngrs`).

### Changed
- Updated to `palpngrs` 0.3.0. The dependency's API changed in a few places: `greyscale_palette()` now returns `Vec<[u8; 3]>` directly (previously `Result`), `read_rgb_palette` and `read_png` now return `palpngrs::Error` instead of `std::io::Error`, and `palettized_image_to_png` now takes the palette by reference. Also dropped the unused `once_cell` dependency.
- The `palpngrs` dependency now carries an explicit version requirement (`version = "0.3", path = "../palpngrs"`) so the sibling checkout becomes a dev-time convenience rather than a hard requirement. Building from a published `ironimage` release will pull `palpngrs` from crates.io once `palpngrs` 0.3 is published there.
- **BREAKING:** The CLI now uses subcommands instead of a `--mode` flag.
  - `ironimage --mode cur-to-png --input X --output Y` is now `ironimage cur-to-png X Y` (input and output are positional).
  - `ironimage --mode png-to-cur ... --x-hotspot X --y-hotspot Y` is now `ironimage png-to-cur <INPUT> <OUTPUT> --hotspot X Y`.
  - `ironimage --generate-shell-completions <SHELL>` is now `ironimage completions <SHELL>`.
  - Each subcommand only exposes the flags that apply to it, so `--use-transparency` is gone from the PNG-to-IMG/CUR directions where it had no effect.
  - Argument validation (required flags, mutually exclusive flags) is now enforced by clap before the application runs, with clap's standard error messages and exit code 2.
- **BREAKING:** Palette selection is now mandatory and explicit. Previously, omitting `--pal-path` silently fell back to a greyscale palette with a warning. Every conversion subcommand now requires at least one of `--pal-path <FILE>` or `--greyscale`; passing neither is rejected by clap with exit code 2. Passing both is allowed and means "try the palette file first; fall back to greyscale (with a warning) if it cannot be read".
- `main` returns `ExitCode` and logs errors exactly once through `Display`; previously the error message could be printed twice (once via `error!`, once via std's `Debug` reporter).
- Logger initialisation moved from `main` into `run` and now runs *after* `Cli::parse()`, so `--help`, `--version` and clap parse errors no longer set up the global logger before clap exits the process. Replaced the `CombinedLogger { TermLogger }` wrapper with a direct call to `TermLogger::init`, since only one logger was ever attached.
- File paths are handled as `PathBuf` / `Path` internally and accepted as `impl AsRef<Path>` at function boundaries, replacing the previous `String`/`&str` plumbing.
- Optional palette path is now passed as `Option<&Path>` instead of `&Option<String>`.
- Negative tests assert on the specific `IronImageError` variant rather than just `Result::is_err()`, so a future refactor that fails for the wrong reason will be caught.
- Test fixtures de-duplicated: the byte-buffer construction shared by `incorrect_size_test` and `roundtrip_test` is now a single `img_bytes(width, height, hotspot, pixels)` helper.

### Fixed
- Overflow in the file-length check of `img_file_to_png` for images of 256×256 or larger: `width * height` was computed in `u16` and wrapped silently. Arithmetic now happens in `u64` before any multiplication.
- Off-by-one in hotspot validation: coordinates equal to the image width or height were accepted, even though they are out of range for a 0-indexed pixel. The check is now `>=` instead of `>`.
- `png_to_img_file` could be called with only one of the two hotspot coordinates, producing a malformed `.CUR` file. Hotspots are now passed as a single `Option<(u16, u16)>`, so partial state is unrepresentable.
- Removed a wasted zero-initialisation of the pixel-data buffer in `img_file_to_png`; the buffer is now extracted from the already-read file contents via `Vec::split_off`.

### Removed
- Top-level flags `--mode`, `--input`, `--output`, `--x-hotspot`, `--y-hotspot`, `--use-transparency` and `--generate-shell-completions`. See the CLI restructure above for their replacements.
- `IronImageError::MissingArgument` and `IronImageError::IllegalArgument` variants and the corresponding helper functions, now that clap handles these cases natively.
- The single-line wrapper functions `cur_to_png` and `img_to_png`; `run()` now calls `img_file_to_png(..., FileKind::Cur)` / `(..., FileKind::Img)` directly. The top-level `CUR_HEADER_LEN` and `IMG_HEADER_LEN` constants were folded into `FileKind::header_len` and are no longer exposed at module scope.

### Migration from 0.2.x
| Before                                                          | After                                                |
|-----------------------------------------------------------------|------------------------------------------------------|
| `ironimage --mode img-to-png --input a.img --output a.png`      | `ironimage img-to-png a.img a.png`                   |
| `ironimage --mode cur-to-png --input a.cur --output a.png ...`  | `ironimage cur-to-png a.cur a.png ...`               |
| `ironimage --mode png-to-img --input a.png --output a.img`      | `ironimage png-to-img a.png a.img`                   |
| `ironimage --mode png-to-cur ... --x-hotspot 7 --y-hotspot 5`   | `ironimage png-to-cur ... --hotspot 7 5`             |
| `ironimage --generate-shell-completions bash`                   | `ironimage completions bash`                         |
| `ironimage --mode img-to-png --input a.img --output a.png` *(no `--pal-path`)* | `ironimage img-to-png a.img a.png --greyscale`       |

Anyone who installed shell completions from a previous release should regenerate them with `ironimage completions <SHELL>`.



## [0.2.0] - 2025-06-09

Packaging release: the project becomes a buildable Cargo crate. No source-level functional changes from 0.1.0.

### Added
- `Cargo.toml` (declaring the project at version `0.2.0`) and `Cargo.lock`.
- `README.md` with usage examples and a command-line options table.
- Project logo (`ironimage.png`).
- `.gitignore`.



## [0.1.0] - 2025-06-08

Initial release.

### Added
- `--mode {cur-to-png, png-to-cur, img-to-png, png-to-img}` for converting between WarCraft I/II `.IMG` / `.CUR` files and PNG in either direction.
- `--input <FILE>` / `--output <FILE>` for source and destination paths.
- `--pal-path <FILE>` for the palette file, with a greyscale fallback (and a warning) when not provided.
- `--x-hotspot` / `--y-hotspot` arguments for cursor click coordinates; required on `png-to-cur`, logged out on `cur-to-png`.
- `--use-transparency` for rendering palette index 0 as a transparent PNG background.
- `--generate-shell-completions <SHELL>` for printing a `clap_complete` shell completion script to stdout.
- Built on `palpngrs` 0.2.x for PNG to palettised-image conversion and palette I/O.
