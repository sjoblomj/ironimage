use clap::{ArgAction, Args, Command, CommandFactory, Parser, Subcommand, ValueHint};
use clap_complete::{generate, Generator, Shell};
use log::{error, info, warn, LevelFilter};
use palpngrs::{greyscale_palette, palettized_image_to_png, read_png, read_rgb_palette, PalettizedImageWithMetadata};
use simplelog::{ColorChoice, Config, TermLogger, TerminalMode};
use std::fs::File;
use std::fmt;
use std::io::{stdout, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Header length of a WarCraft I/II `.CUR` (cursor) file:
/// `u16` x-hotspot, `u16` y-hotspot, `u16` width, `u16` height.
const CUR_HEADER_LEN: u16 = 8;
/// Header length of a WarCraft I/II `.IMG` file: `u16` width, `u16` height.
const IMG_HEADER_LEN: u16 = 4;

#[derive(Parser)]
#[command(version, about = "Converts IMG files (images) and CUR files (cursors) from WarCraft I and II to PNGs and vice versa.")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

/// Arguments shared by every conversion subcommand.
#[derive(Args)]
struct CommonArgs {
    /// Path to the file to convert from.
    #[arg(value_name = "INPUT", value_hint = ValueHint::FilePath)]
    input: PathBuf,

    /// Path to the file to write the result to.
    #[arg(value_name = "OUTPUT", value_hint = ValueHint::FilePath)]
    output: PathBuf,

    /// Path to the palette file. Required unless `--greyscale` is given. When combined with
    /// `--greyscale`, the file is tried first and a warning is logged if it cannot be read,
    /// falling back to the built-in greyscale palette.
    #[arg(
        short, long, value_name = "PALETTE_FILE", value_hint = ValueHint::FilePath,
        required_unless_present = "greyscale",
    )]
    pal_path: Option<PathBuf>,

    /// Use the built-in 256-shade greyscale palette. When combined with `--pal-path`, the
    /// greyscale palette is used as a fallback if the palette file cannot be read.
    #[arg(long)]
    greyscale: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Convert a WarCraft I/II CUR cursor file to PNG.
    CurToPng {
        #[command(flatten)]
        common: CommonArgs,
        /// Create a .png with a transparent background instead of using the colour in palette index 0.
        #[arg(long)]
        use_transparency: bool,
    },

    /// Convert a PNG into a WarCraft I/II CUR cursor file.
    PngToCur {
        #[command(flatten)]
        common: CommonArgs,
        /// Click hotspot coordinates: x then y.
        #[arg(long, value_names = ["X", "Y"], num_args = 2, action = ArgAction::Set, required = true)]
        hotspot: Vec<u16>,
    },

    /// Convert a WarCraft I/II IMG file to PNG.
    ImgToPng {
        #[command(flatten)]
        common: CommonArgs,
        /// Create a .png with a transparent background instead of using the colour in palette index 0.
        #[arg(long)]
        use_transparency: bool,
    },

    /// Convert a PNG into a WarCraft I/II IMG file.
    PngToImg {
        #[command(flatten)]
        common: CommonArgs,
    },

    /// Print a shell completion script to stdout.
    Completions {
        /// Shell to generate completions for.
        #[arg(value_enum)]
        shell: Shell,
    },
}

#[derive(Debug)]
enum IronImageError {
    Io(std::io::Error),
    Palpngrs(palpngrs::Error),
    InvalidInput(String),
}

impl fmt::Display for IronImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e)             => write!(f, "I/O error: {e}"),
            Self::Palpngrs(e)       => write!(f, "{e}"),
            Self::InvalidInput(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for IronImageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e)       => Some(e),
            Self::Palpngrs(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error>  for IronImageError { fn from(e: std::io::Error)  -> Self { Self::Io(e)       } }
impl From<palpngrs::Error> for IronImageError { fn from(e: palpngrs::Error) -> Self { Self::Palpngrs(e) } }

fn main() -> ExitCode {
    match run() {
        Ok(())   => ExitCode::SUCCESS,
        Err(err) => {
            error!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), IronImageError> {
    let cli = Cli::parse();
    TermLogger::init(LevelFilter::Info, Config::default(), TerminalMode::Mixed, ColorChoice::Auto).unwrap();

    match cli.command {
        Commands::CurToPng { common, use_transparency } => {
            cur_to_png(
                common.input,
                common.pal_path.as_deref(),
                common.output,
                use_transparency,
                common.greyscale,
            )?;
        },
        Commands::PngToCur { common, hotspot } => {
            png_to_img_file(
                common.input,
                common.pal_path.as_deref(),
                common.output,
                Some((hotspot[0], hotspot[1])),
                common.greyscale,
            )?;
        },
        Commands::ImgToPng { common, use_transparency } => {
            img_to_png(
                common.input,
                common.pal_path.as_deref(),
                common.output,
                use_transparency,
                common.greyscale,
            )?;
        },
        Commands::PngToImg { common } => {
            png_to_img_file(
                common.input,
                common.pal_path.as_deref(),
                common.output,
                None,
                common.greyscale,
            )?;
        },
        Commands::Completions { shell } => {
            let mut cmd = Cli::command();
            info!("Generating completion file for {shell:?}...");
            print_completions(shell, &mut cmd);
        },
    }

    Ok(())
}

fn invalid_input(msg: impl Into<String>) -> IronImageError {
    IronImageError::InvalidInput(msg.into())
}

fn cur_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
    greyscale:   bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        greyscale,
        CUR_HEADER_LEN,
    )
}

fn img_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
    greyscale:   bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        greyscale,
        IMG_HEADER_LEN,
    )
}

fn img_file_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
    greyscale:   bool,
    header_len:  u16,
) -> Result<(), IronImageError> {

    let mut file = File::open(input_path)?;
    let file_len = file.seek(SeekFrom::End(0))?;
    if  file_len < header_len as u64 {
        return Err(invalid_input("File too small to contain valid data."));
    }

    file.seek(SeekFrom::Start(0))?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;

    let (width, height) = if header_len == CUR_HEADER_LEN {
        let hot_x  = u16::from_le_bytes([buffer[0], buffer[1]]);
        let hot_y  = u16::from_le_bytes([buffer[2], buffer[3]]);
        let width  = u16::from_le_bytes([buffer[4], buffer[5]]);
        let height = u16::from_le_bytes([buffer[6], buffer[7]]);
        info!(
            "x-hotspot: {}, y-hotspot: {}, width: {}, height: {}",
            hot_x, hot_y, width, height,
        );
        (width, height)
    } else {
        let width  = u16::from_le_bytes([buffer[0], buffer[1]]);
        let height = u16::from_le_bytes([buffer[2], buffer[3]]);
        info!("width: {}, height: {}", width, height);
        (width, height)
    };

    let expected_len = header_len as u64 + width as u64 * height as u64;
    if file_len != expected_len {
        return Err(invalid_input(format!(
            "Unexpected file length, expected {expected_len}, got {file_len}",
        )));
    }

    let palettized_image = buffer.split_off(header_len as usize);

    let palette = get_palette(pal_path, greyscale)?;

    palettized_image_to_png(
        palettized_image,
        output_path,
        &palette,
        use_transparency,
        width,
        height,
    )?;
    Ok(())
}

fn png_to_img_file(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    hotspot:     Option<(u16, u16)>,
    greyscale:   bool,
) -> Result<(), IronImageError> {

    let palette = get_palette(pal_path, greyscale)?;
    let image: PalettizedImageWithMetadata<u8, u16> = read_png(input_path, &palette, false)?;

    if let Some((x, y)) = hotspot {
        if x >= image.width {
            return Err(invalid_input(format!(
                "The given x hotspot ({x}) is out of range for image width ({})",  image.width,
            )));
        }
        if y >= image.height {
            return Err(invalid_input(format!(
                "The given y hotspot ({y}) is out of range for image height ({})", image.height,
            )));
        }
    }

    let mut file = File::create(output_path)?;
    if let Some((x, y)) = hotspot {
        file.write_all(&x.to_le_bytes())?;
        file.write_all(&y.to_le_bytes())?;
    }
    file.write_all(&image.width .to_le_bytes())?;
    file.write_all(&image.height.to_le_bytes())?;
    file.write_all(&image.palettized_image)?;
    Ok(())
}

fn get_palette(pal_path: Option<&Path>, greyscale: bool) -> Result<Vec<[u8; 3]>, IronImageError> {
    match (pal_path, greyscale) {
        (Some(path), false) => read_rgb_palette(path).map_err(Into::into),
        (Some(path), true)  => match read_rgb_palette(path) {
            Ok(palette) => Ok(palette),
            Err(e) => {
                warn!(
                    "Failed to read palette '{}' ({e}); falling back to greyscale palette",
                    path.display(),
                );
                Ok(greyscale_palette())
            }
        },
        (None, _) => {
            info!("Using built-in greyscale palette");
            Ok(greyscale_palette())
        }
    }
}


fn print_completions<G: Generator>(generator: G, cmd: &mut Command) {
    generate(
        generator,
        cmd,
        cmd.get_name().to_string(),
        &mut stdout(),
    );
}


#[cfg(test)]
mod tests {
    use super::*;
    use clap::{error::ErrorKind, Parser};
    use clap_complete::Shell;
    use palpngrs::greyscale_palette;
    use std::io::{Error, Write};
    use tempfile::NamedTempFile;

    #[test]
    fn test_file_is_too_small() -> Result<(), Error> {
        let mut cur_file = NamedTempFile::new()?;
        let data = vec![0xDE, 0xAD, 0xBE];
        cur_file.write_all(&data)?;

        assert!(data.len() < 4, "The point of the test is to have an illegally small file");

        let pal_file = NamedTempFile::new()?;
        let out_file = NamedTempFile::new()?;
        let result = cur_to_png(
            cur_file.path(),
            Some(pal_file.path()),
            out_file.path(),
            false,
            false,
        );
        assert!(
            matches!(result, Err(IronImageError::InvalidInput(_))),
            "expected InvalidInput, got {result:?}",
        );

        let result = img_to_png(
            cur_file.path(),
            Some(pal_file.path()),
            out_file.path(),
            false,
            false,
        );
        assert!(
            matches!(result, Err(IronImageError::InvalidInput(_))),
            "expected InvalidInput, got {result:?}",
        );
        Ok(())
    }

    #[test]
    fn test_img_file_has_incorrect_size() -> Result<(), Error> {
        incorrect_size_test(false)
    }

    #[test]
    fn test_cur_file_has_incorrect_size() -> Result<(), Error> {
        incorrect_size_test(true)
    }

    fn incorrect_size_test(is_cur: bool) -> Result<(), Error> {
        let mut file = NamedTempFile::new()?;

        let width: u16 = 2;
        let height: u16 = 2;
        let image_data = &[0x01, 0x02, 0x03, 0x04, 0x05];

        assert!(
            image_data.len() > (width * height) as usize,
            "The point of the test is to have an illegally large image",
        );

        let hotspot = if is_cur { Some((1, 1)) } else { None };
        let data = img_bytes(width, height, hotspot, image_data);
        file.write_all(&data)?;

        let pal_file = NamedTempFile::new()?;
        let out_file = NamedTempFile::new()?;
        let result = if is_cur {
            cur_to_png(file.path(), Some(pal_file.path()), out_file.path(), true, false)
        } else {
            img_to_png(file.path(), Some(pal_file.path()), out_file.path(), true, false)
        };

        assert!(
            matches!(result, Err(IronImageError::InvalidInput(_))),
            "expected InvalidInput, got {result:?}",
        );
        Ok(())
    }

    #[test]
    fn test_converting_img_to_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(None, false)
    }

    #[test]
    fn test_converting_img_to_transparent_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(None, true)
    }

    #[test]
    fn test_converting_cur_to_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(Some((1, 1)), false)
    }

    #[test]
    fn test_converting_cur_to_transparent_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(Some((0, 1)), true)
    }

    fn roundtrip_test(hotspot: Option<(u16, u16)>, use_transparency: bool) -> Result<(), Error> {
        let mut file = NamedTempFile::new()?;

        let is_cur = hotspot.is_some();

        let width:  u16 = 2;
        let height: u16 = 2;
        let image_data = &[0x01, 0x02, 0x03, 0x04];

        let data = img_bytes(width, height, hotspot, image_data);
        file.write_all(&data)?;

        let mut pal_file = NamedTempFile::new()?;
        pal_file.write_all(greyscale_palette().as_flattened())?;
        let png_file = NamedTempFile::with_suffix(".png")?;

        let result = img_file_to_png(
            file.path(),
            Some(pal_file.path()),
            png_file.path(),
            use_transparency,
            false,
            if is_cur { CUR_HEADER_LEN } else { IMG_HEADER_LEN },
        );
        assert!(result.is_ok());

        let result = png_to_img_file(
            png_file.path(),
            Some(pal_file.path()),
            file.path(),
            hotspot,
            false,
        );
        assert!(result.is_ok());

        let mut file = File::open(file)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        assert_eq!(buffer, data);
        Ok(())
    }

    /// Build the raw little-endian byte layout of a WarCraft I/II `.IMG` or
    /// `.CUR` file. If `hotspot` is `Some`, the result has a CUR header
    /// (x-hotspot, y-hotspot, width, height); otherwise an IMG header
    /// (width, height). `pixels` is appended verbatim.
    fn img_bytes(width: u16, height: u16, hotspot: Option<(u16, u16)>, pixels: &[u8]) -> Vec<u8> {
        let mut data = Vec::<u8>::new();
        if let Some((x, y)) = hotspot {
            data.extend_from_slice(&x.to_le_bytes());
            data.extend_from_slice(&y.to_le_bytes());
        }
        data.extend_from_slice(&width .to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(pixels);
        data
    }

    #[test]
    fn test_cli_parses_cur_to_png_with_greyscale() {
        let cli = Cli::try_parse_from([
            "ironimage", "cur-to-png", "in.cur", "out.png", "--greyscale",
        ]).unwrap();
        match cli.command {
            Commands::CurToPng { common, use_transparency } => {
                assert_eq!(common.input,  PathBuf::from("in.cur"));
                assert_eq!(common.output, PathBuf::from("out.png"));
                assert_eq!(common.pal_path, None);
                assert!(common.greyscale);
                assert!(!use_transparency);
            }
            _ => panic!("expected CurToPng"),
        }
    }

    #[test]
    fn test_cli_parses_cur_to_png_with_all_options() {
        let cli = Cli::try_parse_from([
            "ironimage", "cur-to-png", "in.cur", "out.png",
            "-p", "pal.dat", "--use-transparency",
        ]).unwrap();
        match cli.command {
            Commands::CurToPng { common, use_transparency } => {
                assert_eq!(common.pal_path, Some(PathBuf::from("pal.dat")));
                assert!(!common.greyscale);
                assert!(use_transparency);
            }
            _ => panic!("expected CurToPng"),
        }
    }

    #[test]
    fn test_cli_parses_png_to_cur_with_hotspot() {
        let cli = Cli::try_parse_from([
            "ironimage", "png-to-cur", "in.png", "out.cur",
            "--greyscale", "--hotspot", "7", "5",
        ]).unwrap();
        match cli.command {
            Commands::PngToCur { common, hotspot } => {
                assert_eq!(common.input,  PathBuf::from("in.png"));
                assert_eq!(common.output, PathBuf::from("out.cur"));
                assert_eq!(hotspot, vec![7, 5]);
            }
            _ => panic!("expected PngToCur"),
        }
    }

    #[test]
    fn test_cli_png_to_cur_requires_hotspot() {
        let err = Cli::try_parse_from([
            "ironimage", "png-to-cur", "in.png", "out.cur", "--greyscale",
        ]).err().expect("png-to-cur without --hotspot should fail");
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn test_cli_cur_to_png_requires_output_positional() {
        let err = Cli::try_parse_from(["ironimage", "cur-to-png", "in.cur", "--greyscale"])
            .err().expect("cur-to-png without OUTPUT should fail");
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn test_cli_png_to_img_rejects_use_transparency() {
        let err = Cli::try_parse_from([
            "ironimage", "png-to-img", "in.png", "out.img", "--greyscale", "--use-transparency",
        ]).err().expect("--use-transparency is not valid for png-to-img");
        assert_eq!(err.kind(), ErrorKind::UnknownArgument);
    }

    #[test]
    fn test_cli_requires_palette_or_greyscale() {
        let err = Cli::try_parse_from(["ironimage", "cur-to-png", "in.cur", "out.png"])
            .err().expect("must specify either --pal-path or --greyscale");
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn test_cli_accepts_both_pal_path_and_greyscale() {
        let cli = Cli::try_parse_from([
            "ironimage", "cur-to-png", "in.cur", "out.png", "-p", "pal.dat", "--greyscale",
        ]).unwrap();
        match cli.command {
            Commands::CurToPng { common, .. } => {
                assert_eq!(common.pal_path, Some(PathBuf::from("pal.dat")));
                assert!(common.greyscale);
            }
            _ => panic!("expected CurToPng"),
        }
    }

    #[test]
    fn test_get_palette_propagates_error_without_greyscale_fallback() {
        let result = get_palette(Some(Path::new("/nonexistent/palette/file")), false);
        assert!(
            matches!(result, Err(IronImageError::Palpngrs(_))),
            "expected Palpngrs error, got {result:?}",
        );
    }

    #[test]
    fn test_get_palette_falls_back_to_greyscale_when_file_missing() {
        let palette = get_palette(Some(Path::new("/nonexistent/palette/file")), true)
            .expect("greyscale fallback should succeed");
        assert_eq!(palette, greyscale_palette());
    }

    #[test]
    fn test_get_palette_falls_back_to_greyscale_on_wrong_length() -> Result<(), Error> {
        let mut pal_file = NamedTempFile::new()?;
        pal_file.write_all(&[0u8; 100])?; // not 768 bytes -> PaletteFileWrongLength
        let palette = get_palette(Some(pal_file.path()), true)
            .expect("greyscale fallback should succeed");
        assert_eq!(palette, greyscale_palette());
        Ok(())
    }

    #[test]
    fn test_cli_rejects_legacy_mode_flag() {
        let err = Cli::try_parse_from([
            "ironimage", "--mode", "cur-to-png", "--input", "in.cur", "--output", "out.png",
        ]).err().expect("legacy --mode flag should no longer parse");
        assert!(matches!(
            err.kind(),
            ErrorKind::UnknownArgument | ErrorKind::InvalidSubcommand,
        ));
    }

    #[test]
    fn test_cli_parses_completions_subcommand() {
        let cli = Cli::try_parse_from(["ironimage", "completions", "bash"]).unwrap();
        match cli.command {
            Commands::Completions { shell } => assert_eq!(shell, Shell::Bash),
            _ => panic!("expected Completions"),
        }
    }
}
