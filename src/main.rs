use clap::{Command, CommandFactory, Parser, ValueEnum, ValueHint};
use clap_complete::{generate, Generator, Shell};
use log::{error, info, warn, LevelFilter};
use palpngrs::{greyscale_palette, palettized_image_to_png, read_png, read_rgb_palette, PalettizedImageWithMetadata};
use simplelog::{ColorChoice, CombinedLogger, Config, TermLogger, TerminalMode};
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
    /// Specifies the input file path
    #[arg(short, long, value_name = "INPUT_FILE", value_hint = ValueHint::FilePath)]
    input: Option<PathBuf>,

    /// Specifies the output file path
    #[arg(short, long, value_name = "OUTPUT_FILE", value_hint = ValueHint::FilePath)]
    output: Option<PathBuf>,

    /// Path to the palette file
    #[arg(short, long, value_name = "PALETTE_FILE", value_hint = ValueHint::FilePath)]
    pal_path: Option<PathBuf>,

    /// Mode of operation
    #[arg(short, long, value_name = "MODE", value_enum)]
    mode: Option<Mode>,

    /// The x position of where clicks occur.
    /// Must be given in png-to-cur mode; Will be printed out in cur-to-png mode.
    #[arg(short, long, value_name = "X_HOTSPOT")]
    x_hotspot: Option<u16>,

    /// The y position of where clicks occur.
    /// Must be given in png-to-cur mode; Will be printed out in cur-to-png mode.
    #[arg(short, long, value_name = "Y_HOTSPOT")]
    y_hotspot: Option<u16>,

    /// Enable transparency in the PNG images. Default
    /// behavior is to use index 0 in the palette.
    #[arg(long, default_value_t = false)]
    use_transparency: bool,

    /// Generate shell completions
    #[arg(long = "generate-shell-completions", value_enum)]
    generator: Option<Shell>,
}

#[derive(Clone, ValueEnum, PartialEq)]
enum Mode {
    CurToPng,
    PngToCur,
    ImgToPng,
    PngToImg,
}

#[derive(Debug)]
enum IronImageError {
    Io(std::io::Error),
    Palpngrs(palpngrs::Error),
    MissingArgument(String),
    IllegalArgument(String),
    InvalidInput(String),
}

impl fmt::Display for IronImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e)              => write!(f, "I/O error: {e}"),
            Self::Palpngrs(e)        => write!(f, "{e}"),
            Self::MissingArgument(a) => write!(f, "{a} must be specified!"),
            Self::IllegalArgument(a) => write!(f, "{a} must not be specified!"),
            Self::InvalidInput(msg)  => f.write_str(msg),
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
    CombinedLogger::init(
        vec![
            TermLogger::new(LevelFilter::Info, Config::default(), TerminalMode::Mixed, ColorChoice::Auto),
        ]
    ).unwrap();

    match run() {
        Ok(())   => ExitCode::SUCCESS,
        Err(err) => {
            error!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), IronImageError> {
    let args = Cli::parse();
    if let Some(generator) = args.generator {
        let mut cmd = Cli::command();
        info!("Generating completion file for {generator:?}...");
        print_completions(generator, &mut cmd);
        return Ok(());
    }

    if args.mode.is_none() {
        return Err(missing_argument("mode"))
    }
    if args.input.is_none() {
        return Err(missing_argument("input"))
    }
    if args.output.is_none() {
        return Err(missing_argument("output"))
    }
    if args.x_hotspot.is_some() && &args.mode != &Some(Mode::PngToCur) {
        return Err(illegal_argument("x-hotspot"))
    }
    if args.y_hotspot.is_some() && &args.mode != &Some(Mode::PngToCur) {
        return Err(illegal_argument("y-hotspot"))
    }

    match args.mode.unwrap() {
        Mode::CurToPng => {
            cur_to_png(
                args.input.unwrap(),
                args.pal_path.as_deref(),
                args.output.unwrap(),
                args.use_transparency,
            )?;
        },
        Mode::PngToCur => {
            if args.x_hotspot.is_none() {
                return Err(missing_argument("x-hotspot"))
            }
            if args.y_hotspot.is_none() {
                return Err(missing_argument("y-hotspot"))
            }
            png_to_img_file(
                args.input.unwrap(),
                args.pal_path.as_deref(),
                args.output.unwrap(),
                Some((args.x_hotspot.unwrap(), args.y_hotspot.unwrap())),
            )?;
        },
        Mode::ImgToPng => {
            img_to_png(
                args.input.unwrap(),
                args.pal_path.as_deref(),
                args.output.unwrap(),
                args.use_transparency,
            )?;
        },
        Mode::PngToImg => {
            png_to_img_file(
                args.input.unwrap(),
                args.pal_path.as_deref(),
                args.output.unwrap(),
                None,
            )?;
        },
    }

    Ok(())
}

fn missing_argument(arg: &str) -> IronImageError {
    IronImageError::MissingArgument(arg.to_string())
}
fn illegal_argument(arg: &str) -> IronImageError {
    IronImageError::IllegalArgument(arg.to_string())
}
fn invalid_input(msg: impl Into<String>) -> IronImageError {
    IronImageError::InvalidInput(msg.into())
}

fn cur_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        CUR_HEADER_LEN,
    )
}

fn img_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        IMG_HEADER_LEN,
    )
}

fn img_file_to_png(
    input_path:  impl AsRef<Path>,
    pal_path:    Option<&Path>,
    output_path: impl AsRef<Path>,
    use_transparency: bool,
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

    let palette = get_palette(pal_path)?;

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
) -> Result<(), IronImageError> {

    let palette = get_palette(pal_path)?;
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

fn get_palette(pal_path: Option<&Path>) -> Result<Vec<[u8; 3]>, IronImageError> {
    if let Some(path) = pal_path {
        read_rgb_palette(path).map_err(Into::into)
    } else {
        warn!("No palette given - defaulting to greyscale palette");
        Ok(greyscale_palette())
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
        let mut data = Vec::<u8>::new();

        let width: u16 = 2;
        let height: u16 = 2;
        let image_data = &[0x01, 0x02, 0x03, 0x04, 0x05];

        assert!(
            image_data.len() > (width * height) as usize,
            "The point of the test is to have an illegally large image",
        );

        if is_cur {
            data.extend_from_slice(&1_u16.to_le_bytes()); // x-hotspot
            data.extend_from_slice(&1_u16.to_le_bytes()); // y-hotspot
        }
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(image_data);
        file.write_all(&data)?;

        let pal_file = NamedTempFile::new()?;
        let out_file = NamedTempFile::new()?;
        let result = if is_cur {
            cur_to_png(file.path(), Some(pal_file.path()), out_file.path(), true)
        } else {
            img_to_png(file.path(), Some(pal_file.path()), out_file.path(), true)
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
        let mut data = Vec::<u8>::new();

        let is_cur = hotspot.is_some();

        let width:  u16 = 2;
        let height: u16 = 2;
        let image_data = &[0x01, 0x02, 0x03, 0x04];

        if let Some((x, y)) = hotspot {
            data.extend_from_slice(&x.to_le_bytes());
            data.extend_from_slice(&y.to_le_bytes());
        }
        data.extend_from_slice(&width .to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(image_data);
        file.write_all(&data)?;

        let mut pal_file = NamedTempFile::new()?;
        pal_file.write_all(greyscale_palette().as_flattened())?;
        let png_file = NamedTempFile::with_suffix(".png")?;

        let result = img_file_to_png(
            file.path(),
            Some(pal_file.path()),
            png_file.path(),
            use_transparency,
            if is_cur { 8 } else { 4 },
        );
        assert!(result.is_ok());

        let result = png_to_img_file(
            png_file.path(),
            Some(pal_file.path()),
            file.path(),
            hotspot,
        );
        assert!(result.is_ok());

        let mut file = File::open(file)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        assert_eq!(buffer, data);
        Ok(())
    }
}
