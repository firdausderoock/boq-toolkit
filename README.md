# BoQ Toolkit

Local macOS app for cleaning BoQs and filling side-by-side ToC templates. Tauri 2 calls `boq-core` on worker threads. No server or network permissions.

## Build and run on Apple silicon

```sh
npm ci
npm run check && npm test && npm run build
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
npx tauri build -- --locked
open 'target/release/bundle/macos/BoQ Toolkit.app'
```

Node 24+ (Vite 8), Rust, and Xcode command-line tools required. Bundle is ad-hoc signed for local use, not notarized. Run `npx tauri dev` for development (localhost port 1420).

## Use

1. Choose or drop one deal folder. Toggle **Include subfolders (1 level)** to include files directly inside its subfolders. Recent folders are stored locally in `~/Library/Application Support/app.boq-toolkit.desktop/recent-folders.json`.
2. Review file types and checkboxes. PO is reference-only by default. Scanned PDFs and Excel lock files are disabled; tender-spec PDFs identified by name are listed without reading their contents.
3. Choose **Clean BoQ**, **ToC from template**, or both. Pick the BoQ source and edit the detected node count if needed. ToC requires a supported side-by-side `.xlsx` with a BoQ sheet. Low-confidence BoQ rows block export.
4. Open each mapping row to view item descriptions and select BoQ item numbers, add a URL, or enter text. Suggestions do not count as evidence. With no linked evidence, status must be **Unverified**.
5. Switch between the read-only workbook grids. Preview shows cell values, merges, and evidence image slots, not Excel formatting. It shows up to 400 rows per sheet; export includes every row.
6. Export creates versioned `_clean_vN.xlsx` and/or `_filled_vN.xlsx` files next to their sources, with a `.map.json` next to the ToC. Nothing is overwritten. Check warnings and use **Show in Finder** to reveal the last written workbook. Paste vendor screenshots in Excel where indicated.

For a synthetic test, copy `crates/boq-core/tests/fixtures/deal/` to a temporary folder. Replace `Compliance_SYN_rev1.xlsx` with a copy of `crates/boq-core/tests/fixtures/toc_template_j.xlsx` (the former tests classification only). Never export into tracked fixtures.

CLI and core API: [`docs/backend.md`](docs/backend.md).
