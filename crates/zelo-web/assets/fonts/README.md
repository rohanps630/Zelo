# Lazy web fallback fonts (fix-batch P2)

Per-script Noto subsets (SIL OFL 1.1; texts in `licenses/`) fetched
by the web loader only when a shaped run needs that script. They
are **not** in the wasm — `scripts/build_web.sh` copies this
directory next to the wasm (`www/fonts/`) at build time. Sizes,
SHA-256 hashes, source URLs and Unicode ranges are pinned in
`manifest.json`.

Regeneration (fontTools `pyftsubset`, as used for the shipped
files): download the static Regular TTF for each family from the
Google Fonts CSS API (`source_url` in the manifest), then subset
to the manifest ranges with

```
pyftsubset <full.ttf> --unicodes='<ranges>' --layout-features='*'
  --desubroutinize --notdef-glyph --name-IDs='*' --output-file=<id>.ttf
```

Coverage notes: Han ideographs (main block + compatibility +
fullwidth) live in `cjk-zh.ttf` and serve Han glyphs in Japanese
and Korean text too; `cjk-ja.ttf` carries kana + CJK punctuation;
`cjk-ko.ttf` carries Hangul syllables/jamo. `emoji.ttf` is the
monochrome Noto Emoji subset (byte-identical to the desktop-only
copy in `crates/zelo-cpu/assets/NotoEmoji-Regular-subset.ttf`).
