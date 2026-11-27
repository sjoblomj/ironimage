# IronImage

Converts IMG files (images) and CUR files (cursors) from WarCraft I and II to PNGs and vice versa.

![IronImage](ironimage.png)

WarCraft I and WarCraft II used IMG files for things like title screens, images, panel elements, some icons, etc.
The games used CUR files for cursors, which are identical to IMG files, with the addition of an x-hotspot and
y-hotspot (where the click happens).

The IMG format does not store actual RGB colours. Instead, each pixel is represented by a single byte — a number
between 0 and 255. This number is a palette index, pointing to a colour in an external .pal (palette) file. The
file path to a palette file should be provided to IronImage, so that colour conversion can happen correctly. If no
palette file is given, it will use a greyscale palette as fallback.

This tool can convert IMG files to PNG files and back. When converting from PNG to CUR, the x and y hotspots
must be given as parameters.


## 🚀 Usage

Each conversion is its own subcommand. Run `ironimage --help` for the full list,
or `ironimage <subcommand> --help` for the options of a specific subcommand.

### Extract a PNG from an IMG file
```bash
ironimage img-to-png \
  299.img \
  299.png \
  --pal-path 300.pal
```

### Extract a PNG from a CUR file
```bash
ironimage cur-to-png \
  309.cur \
  green_eagle.png \
  --pal-path 2.pal \
  --use-transparency
```

### Create an IMG from a PNG file
```bash
ironimage png-to-img \
  panel.png \
  298.img \
  --pal-path 2.pal
```

### Create a CUR from a PNG file
```bash
ironimage png-to-cur \
  cursor.png \
  265.cur \
  --pal-path 262.pal \
  --hotspot 7 5
```


### Compiling

```bash
cargo build --release
```

This will create a binary in the `target/release` directory.

### Testing

Run unit tests:

```bash
cargo test
```


## 🧩 Subcommands and Options

| Subcommand    | Usage                                                          |
|---------------|----------------------------------------------------------------|
| `cur-to-png`  | `ironimage cur-to-png <INPUT> <OUTPUT> [OPTIONS]`              |
| `png-to-cur`  | `ironimage png-to-cur <INPUT> <OUTPUT> --hotspot <X> <Y> [OPTIONS]` |
| `img-to-png`  | `ironimage img-to-png <INPUT> <OUTPUT> [OPTIONS]`              |
| `png-to-img`  | `ironimage png-to-img <INPUT> <OUTPUT> [OPTIONS]`              |
| `completions` | `ironimage completions <SHELL>` — prints a shell completion script to stdout |

| Option               | Applies to                              | Description                                                                              |
|----------------------|-----------------------------------------|------------------------------------------------------------------------------------------|
| `<INPUT>`            | all conversion subcommands              | Path to the file to convert from                                                         |
| `<OUTPUT>`           | all conversion subcommands              | Path to the output file                                                                  |
| `-p`, `--pal-path`   | all conversion subcommands              | Path to the palette file. Defaults to a greyscale palette if omitted                     |
| `--hotspot <X> <Y>`  | `png-to-cur` (required)                 | Click hotspot coordinates: x then y                                                      |
| `--use-transparency` | `cur-to-png`, `img-to-png`              | Creates a .png with a transparent background instead of using the colour in palette index 0 |


## Integrations

Some integrations between IronImage and other software are in the `integrations` directory, see [here](integrations/README.md).
