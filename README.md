# Elephicon

[![GitHub license](https://img.shields.io/github/license/sprout2000/elephicon)](https://github.com/sprout2000/elephicon/blob/main/LICENSE.md)

**Elephicon** is a desktop app that **generates [Apple ICNS](https://en.wikipedia.org/wiki/Apple_Icon_Image_format) and [Microsoft ICO](<https://en.wikipedia.org/wiki/ICO_(file_format)>) files from PNG, SVG, WebP and JPEG files.** It also converts ICO and ICNS files to each other. The conversion is a Rust port of [png2icons](https://github.com/idesis-gmbh/png2icons).

## :green_book: Usage

- The ideal input is a _1024×1024_ pixel, 24-bit PNG file with an alpha channel, but other dimensions and most other PNG formats will also work.
- SVG files are rendered at _1024×1024_ pixels, whatever their size is.
- JPEG files have no transparency, so the icons will have an opaque background.
- ICO files are always converted to ICNS and ICNS files to ICO. The largest image in the file is used.
- If you only need ICO files, _256×256_ pixels is enough.
- You can also create icons from non-square images.
- Various settings are available from the context menu.

<img width="50%" alt="animation" src="https://user-images.githubusercontent.com/52094761/144979888-d796c672-ee0a-44cc-bfa2-abce6513d192.gif" />

## :inbox_tray: Download

**Binaries of this version _(built with [Tauri](https://tauri.app/))_ are not distributed.** Please [build the app from source](#hammer_and_wrench-building-from-source).

## :rainbow: Included Icon Sizes

| Dimension  | ICO | ICNS |
| :--------- | :-: | :--: |
| 16x16      | ✅  |  ✅  |
| 16x16@2x   |     |  ✅  |
| 24x24      | ✅  |      |
| 32x32      | ✅  |  ✅  |
| 32x32@2x   |     |  ✅  |
| 48x48      | ✅  |      |
| 64x64      | ✅  |      |
| 72x72      | ✅  |      |
| 96x96      | ✅  |      |
| 128x128    | ✅  |  ✅  |
| 128x128@2x |     |  ✅  |
| 256x256    | ✅  |  ✅  |
| 256x256@2x |     |  ✅  |
| 512x512    |     |  ✅  |
| 512x512@2x |     |  ✅  |

## :globe_with_meridians: Supported Languages (App Menu)

| Language   |  Code   |
| :--------- | :-----: |
| Azərbaycan |  `az`   |
| Deutsch    |  `de`   |
| English    |  `en`   |
| Español    |  `es`   |
| Français   |  `fr`   |
| Italiano   |  `it`   |
| 日本語     |  `ja`   |
| Malayalam  |  `ml`   |
| Português  |  `pt`   |
| Русский    |  `ru`   |
| Türkçe     |  `tr`   |
| Українська |  `uk`   |
| 简体中文   | `zh-CN` |

## :beers: Contributing

You can easily contribute to this repository by providing a translation.

1. Create `{language_code}.json` _(e.g. `nl.json`)_ in `src/locales`, based on `en.json`. It must have the same keys as `en.json`.
2. Add the language to `LANGUAGES` in `src-tauri/src/locales.rs`.

```diff
  pub const LANGUAGES: &[Language] = &[
      ...
+     language!("nl", "Nederlands", "nl.json"),
      ...
  ];
```

3. Make sure `cargo test` passes in `src-tauri` _(see [Development](#wrench-development))_.
4. Send a [pull request](https://github.com/sprout2000/elephicon/pulls) to this repository.

<!-- ## :tada: Contributors

Thanks go to these wonderful people :slightly_smiling_face::

<a href="https://github.com/sprout2000/elephicon/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=sprout2000/elephicon" />
</a> -->

## :hammer_and_wrench: Building from Source

You will need to have [Node.js](https://nodejs.org/), [Git](https://git-scm.com/) and the [prerequisites of Tauri](https://tauri.app/start/prerequisites/) _(including Rust)_ installed.

```sh
# 1. Clone this repo
git clone https://github.com/sprout2000/elephicon.git

# 2. Install dependencies
cd elephicon
npm install

# 3. Build the app and create an installer
npm run build
```

The installer will be created in the `src-tauri/target/release/bundle` directory.

## :wrench: Development

```sh
# Start the app in development mode
npm run dev

# Lint and format the web code with Biome
npm run lint

# Test, lint and format the Rust code
cd src-tauri
cargo test
cargo clippy
cargo fmt
```

## :copyright: Copyright

### [png2icons](https://github.com/idesis-gmbh/png2icons)

MIT © [idesis GmbH](https://www.idesis.de), Rellinghauser Straße 334F, D-45136 Essen

### Elephicon

Copyright (c) 2020-present sprout2000
