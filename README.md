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

### Extract a PNG from an IMG file
```bash
ironimage \
  --mode img-to-png \
  --input 299.img \
  --pal-path 300.pal \
  --output 299.png
```

### Extract a PNG from a CUR file
```bash
ironimage \
  --mode img-to-cur \
  --input 309.cur \
  --pal-path 2.pal \
  --output green_eagle.png \
  --use-transparency
```

### Create an IMG from a PNG file
```bash
ironimage \
  --mode png-to-img \
  --input panel.png \
  --pal-path 2.pal \
  --output 298.img
```

### Create a CUR from a PNG file
```bash
ironimage \
  --mode png-to-cur \
  --input cursor.png \
  --pal-path 262.pal \
  --output 265.cur \
  --x-hotspot 7 \
  --y-hotspot 5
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


## 🧩 Command-Line Options
| Flag                 | Description                                                                                                        |
|----------------------|--------------------------------------------------------------------------------------------------------------------|
| `--mode`             | Which operation to perform: `img-to-png`, `cur-to-png`, `png-to-img` or `png-to-cur`                               |
| `--input`            | Path to the file to convert from                                                                                   |
| `--pal-path`         | Path to the palette file                                                                                           |
| `--output`           | Path to the output file                                                                                            |
| `--x-hotspot`        | The x position of where the click happens. Must be given in mode `png-to-cur` (and may only be given in that mode) |
| `--y-hotspot`        | The y position of where the click happens. Must be given in mode `png-to-cur` (and may only be given in that mode) |
| `--use-transparency` | Creates .png with transparent background instead of using the colour in palette index 0                            |


## Integrations

Some integrations between IronImage and other software are in the `integrations` directory, see [here](integrations/README.md).
