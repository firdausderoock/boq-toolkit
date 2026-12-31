# Spec Translator

Spec Translator turns Indonesian tender spec lines into HPE option candidates from QuickSpecs PDFs you keep on your
Mac. Every candidate cites the QuickSpecs file, page and source line, and gets a verdict. Use it to narrow the search
before OCA. It does not configure servers.

## Use

1. **Library folder.** In the sidebar, switch to **Spec Translator** and **Choose folder…**. Pick a folder of
   QuickSpecs PDFs you downloaded from HPE yourself. Subfolders are included. The app shows the files, platforms,
   pages, SKU rows, unreadable pages and the index time. The platform (`DL380 Gen12`, `XD685`) comes from each
   document's title. The index is cached per folder, so the next start only reads PDFs that changed. **Re-index**
   picks up added, changed or removed files. Recent folders are listed for one-click reuse.
2. **Spec lines.** Paste one requirement per line, or use **Load from file…** to load a DOCX, PDF, XLSX/XLS/ODS or
   CSV. Check the loaded lines before you match: headings and notes come in too, and they show as Unverified
   "not parsed". Then press **Find candidates** or ⌘↩.
3. **Verdicts.** Each line is split into constraints (for example clock ≥ 2.4 GHz and cores ≥ 32), and each constraint
   gets a verdict per platform:
   - **Meets**: up to 3 cited SKUs that satisfy it, closest fit first. A Meets always has a citation.
   - **Cannot meet**: the library has rows with this attribute but none fits. The nearest row is shown.
   - **Unverified**: the reason is shown. Common reasons: the line was not parsed; no row states the attribute (socket
     count, bay count and maximum memory sit in QuickSpecs prose, not in SKU rows); the memory total is above the
     largest module (it depends on the module count); a RAID level is not named on any SKU row; or the line names
     Intel or AMD without `setara` and the fitting CPU is the other vendor.
   - A `setara` tag means the line accepts an equivalent.
   - A row only fits if the same part meets the whole line: `4 port 25 GbE` needs one 4-port 25Gb card. A line that
     names `NVMe`, `SAS` or `SATA` only fits drives of that interface.
   Narrow **Platforms** to the servers you are considering. **Compare platforms** shows lines × platforms with the
   worst verdict per cell and an "N of M meet" count per platform. Click a source to copy it.
4. **Export.** **Copy TSV** pastes straight into Excel. **Save XLSX…** writes a new `<name>_vN.xlsx` with headers at
   B5 and plain cells. It never overwrites a file. Both exports carry the spec line, parsed constraint, platform,
   SKU, description, verdict, source and source line.

The footer under the results lists the files that were searched. Read **Cannot meet** as "not in these files".

## Limits

- **No OCR.** Scanned or image-only pages are counted as unreadable and skipped. The index status lists them.
- **No OCA.** Verdicts do not check option dependencies, slot or riser limits, thermal rules or supported mixes.
  Validate the final configuration in OCA.
- **No pricing.** Prices, costs and margins are never read or written.
- **Rules parser.** Lines are read with fixed Bahasa and English keywords: component words (prosesor, memori,
  SSD/NVMe, RAID, NIC/LAN, HBA/FC, GPU, PSU/catu daya, rak/U, garansi), operators (min./minimal/sekurang-kurangnya/
  atau lebih, maks./maksimal/tidak lebih dari, `≥`/`>=`/`≤`/`<=`, setara), ranges (`antara X–Y`, `X–Y`, `X - Y`, `X — Y`, `X s/d Y`,
  `sd`, `s.d.`, `sampai (dengan)`, unit on one or both ends; without `antara` the ends must rise) and units.
  `hingga 4 TB` alone means expandable to, and so does `maksimal 2 TB` memory after a `minimal` value
  (`Memori minimal 256 GB maksimal 2 TB`). A line splits at `;`, `, `, `dan` and at a `/` between two values with
  units; each part names its own component, and a unit that cannot belong to it moves to its own (`3 tahun` is
  warranty, `800 W` is PSU). A turbo/boost clock is skipped, never read as base clock. `2 (dua) prosesor` is a CPU
  count. Free-form
  sentences without a number and a unit are Unverified "not parsed".
- **Cannot meet = not in this library.** It does not mean HPE has no such option. Add the right QuickSpecs and
  re-index.
- **GB/TB are decimal.** 1 TB = 1000 GB, which is how HPE drive and memory sizes are written.
- **Numbers.** `2,4` and `2.4` are both 2.4. A `.` or `,` followed by exactly 3 digits (`1.000`, `1,600`,
  `1,000,000`) is a thousands separator before W, GB and counts, and a decimal before GHz (`2,400 GHz` = 2.4). Before
  any other unit (`3,840 TB`, `2,500 GbE`) it is ambiguous and the line is Unverified "ambiguous number". With both
  marks the last one is the decimal: `1.000,5` = `1,000.5` = 1000.5. A space between digit groups (`1 000 W`,
  `2 048 GB`) is also ambiguous (one thousand, or 2 × 800 W?), so the line is Unverified. Write `1000` to be safe.
  No-break spaces from DOCX count as spaces.
- A SKU description that wraps onto a second line keeps only its first line.
- Rack height cites the bezel or rail kit that states the chassis U, not the server SKU.

## Privacy

Everything runs locally. The app has no network permission. It never downloads QuickSpecs, and it sends no spec text,
file or result anywhere: no cloud, no LLM, no telemetry. It only reads the library folder and the file you load. It
writes only the index cache (in the app data folder) and the XLSX you save. Source files are never modified.

## Measured

On an Apple M5, 17 server QuickSpecs (1,154 pages) cold-index in under 5 s and re-open from the cache in under 10 ms.
A 10-line query takes 3 ms or less. Details: [spec-translator-smoke.md](spec-translator-smoke.md).
