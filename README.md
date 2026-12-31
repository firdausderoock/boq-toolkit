# BoQ Toolkit

Local macOS app for cleaning BoQs and filling side-by-side ToC templates. Tauri 2 calls `boq-core` on worker threads. No server or network permissions.

![Files found: each file in the deal folder classified and read](docs/screenshots/2-files-found.png)

<details><summary>More screenshots</summary>

![Step 1: select a deal folder](docs/screenshots/1-select-folder.png)

</details>

## Install

Requirements: a Mac with Apple silicon (M1 or later).

There are no prebuilt downloads yet, so build the app once from source:

1. Install the tools (one time):
   ```sh
   xcode-select --install                                           # Xcode command-line tools
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust
   brew install node                                                # Node 24+ (or use nvm)
   ```
2. Clone and build:
   ```sh
   git clone https://github.com/firdausderoock/boq-toolkit.git
   cd boq-toolkit
   npm ci
   npx tauri build -- --locked
   ```
3. Install the app:
   ```sh
   cp -R "target/release/bundle/macos/BoQ Toolkit.app" /Applications/
   ```
4. Open **BoQ Toolkit** from Applications or Spotlight. The app is ad-hoc signed, not notarized, so the first launch needs **right-click → Open**. If macOS still blocks it, go to **System Settings → Privacy & Security** and click **Open Anyway**.

To update, run `git pull` and repeat steps 2 and 3.

## Use

1. Choose or drop one deal folder. Toggle **Include subfolders (1 level)** to include files directly inside its subfolders. Recent folders are stored locally in `~/Library/Application Support/app.boq-toolkit.desktop/recent-folders.json`.
2. Review file types and checkboxes. PO is reference-only by default. Scanned PDFs and Excel lock files are disabled; tender-spec PDFs identified by name are listed without reading their contents.
3. Choose **Clean BoQ**, **ToC from template**, or both. Pick the BoQ source and edit the detected node count if needed. ToC requires a supported side-by-side `.xlsx` with a BoQ sheet. Low-confidence BoQ rows block export.
4. Open each mapping row to view item descriptions and select BoQ item numbers, add a URL, or enter text. Suggestions do not count as evidence. With no linked evidence, status must be **Unverified**.
5. Switch between the read-only workbook grids. Preview shows cell values, merges, and evidence image slots, not Excel formatting. It shows up to 400 rows per sheet; export includes every row.
6. Export creates versioned `_clean_vN.xlsx` and/or `_filled_vN.xlsx` files next to their sources, with a `.map.json` next to the ToC. Nothing is overwritten. Check warnings and use **Show in Finder** to reveal the last written workbook. Paste vendor screenshots in Excel where indicated.

For a synthetic test, copy `crates/boq-core/tests/fixtures/deal/` to a temporary folder. Replace `Compliance_SYN_rev1.xlsx` with a copy of `crates/boq-core/tests/fixtures/toc_template_j.xlsx` (the former tests classification only). Never export into tracked fixtures.

### Spec Translator

Switch to **Spec Translator** at the top of the sidebar. It is separate from the BoQ flow.

1. **Choose folder…** with the QuickSpecs PDFs you downloaded. The app indexes every PDF in it (subfolders too) and shows files, platforms, pages, rows, unreadable pages and the time taken. The index is cached per folder in `~/Library/Application Support/app.boq-toolkit.desktop/spec-index/`, so only changed PDFs are read again; **Re-index** picks up new or changed files. Recent libraries are kept in `recent-spec-libraries.json` in the same folder.
2. Paste spec lines (one requirement per line) or **Load from file…** (DOCX, PDF, XLSX/XLS/ODS, CSV; review the loaded lines before matching). **Find candidates** or ⌘↩ runs the match.
3. Narrow the **Platforms** if needed. **Spec lines** lists each parsed constraint per platform with up to 3 candidates, a verdict (Meets, Cannot meet with the nearest option, Unverified with the reason; a `setara` tag when the line accepts an equivalent) and the source file, page and line. Click a source to copy it. **Compare platforms** shows spec lines × platforms with the worst verdict per cell, to see which server fits the tender.
4. **Copy TSV** pastes into Excel; **Save XLSX…** writes a new `<name>_vN.xlsx` and never overwrites. Cannot meet means "not in this library", not "HPE can't". No prices are read or written. Scanned pages are listed, not OCR'd.

Usage, limits and privacy: [`docs/spec-translator.md`](docs/spec-translator.md). Real-QuickSpecs results and timings: [`docs/spec-translator-smoke.md`](docs/spec-translator-smoke.md).

## Develop

```sh
npm ci
npm run check && npm test && npm run build
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
npx tauri dev          # live reload on localhost:1420
```

CLI and core API: [`docs/backend.md`](docs/backend.md).

## License

[MIT](LICENSE)
