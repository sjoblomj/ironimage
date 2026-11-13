use clap::{Command, CommandFactory, Parser, ValueEnum, ValueHint};
use clap_complete::{generate, Generator, Shell};
use log::{error, info, warn, LevelFilter};
use palpngrs::{greyscale_palette, palettized_image_to_png, read_png, read_rgb_palette, PalettizedImageWithMetadata};
use simplelog::{ColorChoice, CombinedLogger, Config, TermLogger, TerminalMode};
use std::fs::File;
use std::fmt;
use std::io::{stdout, Read, Seek, SeekFrom, Write};

#[derive(Parser)]
#[command(version, about = "Converts IMG files (images) and CUR files (cursors) from WarCraft I and II to PNGs and vice versa.")]
struct Cli {
    /// Specifies the input file path
    #[arg(short, long, value_name = "INPUT_FILE", value_hint = ValueHint::FilePath)]
    input: Option<String>,

    /// Specifies the output file path
    #[arg(short, long, value_name = "OUTPUT_FILE", value_hint = ValueHint::FilePath)]
    output: Option<String>,

    /// Path to the palette file
    #[arg(short, long, value_name = "PALETTE_FILE", value_hint = ValueHint::FilePath)]
    pal_path: Option<String>,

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

fn main() -> Result<(), IronImageError> {
    CombinedLogger::init(
        vec![
            TermLogger::new(LevelFilter::Info, Config::default(), TerminalMode::Mixed, ColorChoice::Auto),
        ]
    ).unwrap();

    let args = Cli::parse();
    if let Some(generator) = args.generator {
        let mut cmd = Cli::command();
        info!("Generating completion file for {generator:?}...");
        print_completions(generator, &mut cmd);
        return Ok(());
    }

    if args.mode.is_none() {
        return Err(throw_missing_argument_error("mode"))
    }
    if args.input.is_none() {
        return Err(throw_missing_argument_error("input"))
    }
    if args.output.is_none() {
        return Err(throw_missing_argument_error("output"))
    }
    if args.x_hotspot.is_some() && &args.mode != &Some(Mode::PngToCur) {
        return Err(throw_illegal_argument_error("x-hotspot"))
    }
    if args.y_hotspot.is_some() && &args.mode != &Some(Mode::PngToCur) {
        return Err(throw_illegal_argument_error("y-hotspot"))
    }

    match args.mode.unwrap() {
        Mode::CurToPng => {
            cur_to_png(
                &args.input   .unwrap(),
                &args.pal_path,
                &args.output  .unwrap(),
                args.use_transparency,
            )?;
        },
        Mode::PngToCur => {
            if args.x_hotspot.is_none() {
                return Err(throw_missing_argument_error("x-hotspot"))
            }
            if args.y_hotspot.is_none() {
                return Err(throw_missing_argument_error("y-hotspot"))
            }
            png_to_img_file(
                &args.input   .unwrap(),
                &args.pal_path,
                &args.output  .unwrap(),
                args.x_hotspot,
                args.y_hotspot,
            )?;
        },
        Mode::ImgToPng => {
            img_to_png(
                &args.input   .unwrap(),
                &args.pal_path,
                &args.output  .unwrap(),
                args.use_transparency,
            )?;
        },
        Mode::PngToImg => {
            png_to_img_file(
                &args.input   .unwrap(),
                &args.pal_path,
                &args.output  .unwrap(),
                None,
                None,
            )?;
        },
    }

    Ok(())
}

fn throw_missing_argument_error(arg: &str) -> IronImageError {
    let err = IronImageError::MissingArgument(arg.to_string());
    error!("{}", err);
    err
}
fn throw_illegal_argument_error(arg: &str) -> IronImageError {
    let err = IronImageError::IllegalArgument(arg.to_string());
    error!("{}", err);
    err
}
fn throw_invalid_input_error(msg: impl Into<String>) -> IronImageError {
    let err = IronImageError::InvalidInput(msg.into());
    error!("{}", err);
    err
}

fn cur_to_png(
    input_path:  &str,
    pal_path:    &Option<String>,
    output_path: &str,
    use_transparency: bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        8,
    )
}

fn img_to_png(
    input_path:  &str,
    pal_path:    &Option<String>,
    output_path: &str,
    use_transparency: bool,
) -> Result<(), IronImageError> {
    img_file_to_png(
        input_path,
        pal_path,
        output_path,
        use_transparency,
        4,
    )
}

fn img_file_to_png(
    input_path:  &str,
    pal_path:    &Option<String>,
    output_path: &str,
    use_transparency: bool,
    header_len:  u16,
) -> Result<(), IronImageError> {

    let mut file = File::open(input_path)?;
    let file_len = file.seek(SeekFrom::End(0))?;
    if  file_len < header_len as u64 {
        return Err(throw_invalid_input_error("File too small to contain valid data."));
    }

    file.seek(SeekFrom::Start(0))?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;

    let (width, height) = if header_len == 8 {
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
        return Err(throw_invalid_input_error(format!(
            "Unexpected file length, expected {expected_len}, got {file_len}",
        )));
    }

    let mut palettized_image = vec![0; width as usize * height as usize];
    palettized_image.copy_from_slice(&buffer[header_len as usize ..]);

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
    input_path:  &str,
    pal_path:    &Option<String>,
    output_path: &str,
    x_hotspot:   Option<u16>,
    y_hotspot:   Option<u16>,
) -> Result<(), IronImageError> {

    let palette = get_palette(pal_path)?;
    let image: PalettizedImageWithMetadata<u8, u16> = read_png(input_path, &palette, false)?;

    if x_hotspot > Some(image.width) {
        return Err(throw_invalid_input_error(format!(
            "The given x hotspot ({}) is greater than image width ({})",  x_hotspot.unwrap(), image.width,
        )));
    }
    if y_hotspot > Some(image.height) {
        return Err(throw_invalid_input_error(format!(
            "The given y hotspot ({}) is greater than image height ({})", y_hotspot.unwrap(), image.height,
        )));
    }

    let mut file = File::create(output_path)?;
    if x_hotspot.is_some() && y_hotspot.is_some() {
        file.write_all(&x_hotspot.unwrap().to_le_bytes())?;
        file.write_all(&y_hotspot.unwrap().to_le_bytes())?;
    }
    file.write_all(&image.width .to_le_bytes())?;
    file.write_all(&image.height.to_le_bytes())?;
    file.write_all(&image.palettized_image)?;
    Ok(())
}

fn get_palette(pal_path: &Option<String>) -> Result<Vec<[u8; 3]>, IronImageError> {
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

        let result = cur_to_png(
            cur_file.path().to_str().unwrap(),
            &Some(NamedTempFile::new()?.path().to_str().unwrap().to_string()),
            NamedTempFile::new()?.path().to_str().unwrap(),
            false,
        );
        assert!(result.is_err());

        let result = img_to_png(
            cur_file.path().to_str().unwrap(),
            &Some(NamedTempFile::new()?.path().to_str().unwrap().to_string()),
            NamedTempFile::new()?.path().to_str().unwrap(),
            false,
        );
        assert!(result.is_err());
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

        let result = if is_cur {
            cur_to_png(
                file.path().to_str().unwrap(),
                &Some(NamedTempFile::new()?.path().to_str().unwrap().to_string()),
                NamedTempFile::new()?.path().to_str().unwrap(),
                true,
            )
        } else {
            img_to_png(
                file.path().to_str().unwrap(),
                &Some(NamedTempFile::new()?.path().to_str().unwrap().to_string()),
                NamedTempFile::new()?.path().to_str().unwrap(),
                true,
            )
        };

        assert!(result.is_err());
        Ok(())
    }

    #[test]
    fn test_converting_img_to_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(None, None, false)
    }

    #[test]
    fn test_converting_img_to_transparent_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(None, None, true)
    }

    #[test]
    fn test_converting_cur_to_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(Some(1), Some(1), false)
    }

    #[test]
    fn test_converting_cur_to_transparent_png_and_back_gives_identical_result() -> Result<(), Error> {
        roundtrip_test(Some(2), Some(2), true)
    }

    fn roundtrip_test(x_hotspot: Option<u16>, y_hotspot: Option<u16>, use_transparency: bool) -> Result<(), Error> {
        let mut file = NamedTempFile::new()?;
        let mut data = Vec::<u8>::new();

        let is_cur = x_hotspot.is_some() && y_hotspot.is_some();

        let width:  u16 = 2;
        let height: u16 = 2;
        let image_data = &[0x01, 0x02, 0x03, 0x04];

        if is_cur {
            data.extend_from_slice(&x_hotspot.unwrap().to_le_bytes());
            data.extend_from_slice(&y_hotspot.unwrap().to_le_bytes());
        }
        data.extend_from_slice(&width .to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(image_data);
        file.write_all(&data)?;

        let mut pal_file = NamedTempFile::new()?;
        pal_file.write_all(greyscale_palette().as_flattened())?;
        let pal_path = pal_file.path().to_str().unwrap();
        let png_file = NamedTempFile::with_suffix(".png")?;

        let result = img_file_to_png(
            file.path().to_str().unwrap(),
            &Some(pal_path.to_string()),
            png_file.path().to_str().unwrap(),
            use_transparency,
            if is_cur { 8 } else { 4 },
        );
        assert!(result.is_ok());

        let result = png_to_img_file(
            png_file.path().to_str().unwrap(),
            &Some(pal_path.to_string()),
            file.path().to_str().unwrap(),
            x_hotspot,
            y_hotspot,
        );
        assert!(result.is_ok());

        let mut file = File::open(file)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        assert_eq!(buffer, data);
        Ok(())
    }
}
