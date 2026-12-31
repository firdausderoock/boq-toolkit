# Spec Translator smoke test: real QuickSpecs

Run on 2026-12-31 on an Apple M5 MacBook, release build. Every PDF is an official HPE QuickSpecs that was already on
the Mac. The test worked on copies in a temp folder, and the copies were deleted afterwards. The spec lines are
synthetic, so there is no customer text, deal name or price here. Files are cited by their HPE document number.

Reproduce:

```sh
cargo run --release --locked -p spec-match --example smoke -- <folder of QuickSpecs PDFs> <lines.txt>
# SMOKE_ROWS=1 also prints every indexed row as JSON
```

The example clears its cache in the system temp dir, indexes once cold, indexes again from the cache, then runs
`match_lines(parse(lines), lib, [], 3)` (all platforms, top 3).

## Library

| Doc | Platform detected | Pages | SKU rows |
|---|---|---:|---:|
| a50004307enw | DL380 Gen11 | 87 | 434 |
| a00073551enw | DL380 Gen12 | 101 | 514 |
| a00047453enw | DL380a Gen12 | 35 | 192 |
| a50009217enw | DL145 Gen11 | 100 | 864 |
| a50004315enw | DL320 Gen11 | 68 | 271 |
| a50004283enw | DL320 Gen12 | 60 | 302 |
| a50004297enw | DL325 Gen11 | 61 | 348 |
| a50009232enw | DL325 Gen12 | 61 | 376 |
| a50004298enw | DL345 Gen11 | 70 | 325 |
| a50009233enw | DL345 Gen12 | 62 | 401 |
| a50004306enw | DL360 Gen11 | 112 | 409 |
| a50006984enw | DL360 Gen12 | 112 | 495 |
| a50004299enw | DL365 Gen11 | 61 | 332 |
| a50009209enw | DL384 Gen12 | 29 | 137 |
| a50004300enw | DL385 Gen11 | 95 | 488 |
| a00073553enw | XD685 | 26 | 62 |
| a50009220enw | XD690 | 14 | 33 |

All 17 files got the right platform from the title. **Unreadable pages: 0 of 1,154.** No file errors.

## Timings

Three runs per set. The cache was cleared before each cold index.

| Set | Files | Pages | Rows | Cold index (3 runs) | From cache | Query, 10 lines | Target |
|---|---:|---:|---:|---|---:|---:|---|
| DL380 family | 3 | 223 | 1,140 | 0.90 / 0.90 / 0.92 s | 2 ms | < 1 ms (61 results) | index < 30 s, query < 1 s |
| First 10 by name | 10 | 600 | 3,376 | 2.46 / 2.47 / 2.47 s | 5 ms | 1 ms (171 results) | index < 30 s, query < 1 s |
| Whole library | 17 | 1,154 | 5,983 | 4.77 / 4.78 / 4.89 s | 8 ms | 3 ms (317 results) | index < 30 s, query < 1 s |

All sets pass. The full library cold-indexes in under 5 s, about 4 ms per page, and every query takes 3 ms or less.

## Spec lines (synthetic)

1. `Prosesor min. 2 x Intel Xeon 2,4 GHz, minimal 32 core per prosesor`
2. `Memori minimal 512 GB DDR5 ECC RDIMM, dapat ditingkatkan hingga 4 TB`
3. `Media penyimpanan minimal 4 x NVMe SSD 3,84 TB hot-plug`
4. `RAID controller dengan cache minimal 4 GB, mendukung RAID 0, 1, 5, 6, 10`
5. `Network adapter minimal 4 port 25 GbE SFP28`
6. `FC HBA minimal 2 port 32 Gb atau setara`
7. `GPU akselerator minimal 48 GB memori`
8. `Hot-plug redundant power supply minimal 1.600 W`
9. `Form factor rack maksimal 2U`
10. `Garansi minimal 3 tahun`

All 10 lines parsed: 20 constraints in total. `2,4` and `3,84` read as decimals, `1.600 W` reads as 1600 W, and
`hingga 4 TB` reads as max capacity.

## Results: DL380 family (3 files)

The Top SKU is the best Meets candidate. On Cannot meet it is the nearest row. Cited = document number and page.

| # | Constraint | Platform | Verdict | Top SKU | Cited | Row / reason |
|---|---|---|---|---|---|---|
| 1 | cpu count ≥ 2 | all 3 | Unverified | | | no cpu count value found (socket count is in the chassis text, not a SKU row) |
| 1 | cpu clock ≥ 2.4 GHz | DL380 Gen11 | Meets | P49622-B21 | a50004307enw p.38 | Intel Xeon-Gold 6448H 2.4GHz 32-core 250W Processor for HPE |
| 1 | cpu clock ≥ 2.4 GHz | DL380 Gen12 | Meets | P71117-B21 | a00073551enw p.34 | Intel Xeon 6710E 2.4GHz 64-core 205W Processor for HPE |
| 1 | cpu clock ≥ 2.4 GHz | DL380a Gen12 | Meets | P71117-B21 | a00047453enw p.17 | Intel Xeon 6710E 2.4GHz 64-core 205W Processor for HPE |
| 1 | cpu cores ≥ 32 | DL380 Gen11 | Meets | P49622-B21 | a50004307enw p.38 | Intel Xeon-Gold 6448H 2.4GHz 32-core 250W Processor for HPE |
| 1 | cpu cores ≥ 32 | DL380 Gen12 | Meets | P74573-B21 | a00073551enw p.34 | Intel Xeon 6730P 2.5GHz 32-core 250W Processor for HPE |
| 1 | cpu cores ≥ 32 | DL380a Gen12 | Meets | P74573-B21 | a00047453enw p.17 | Intel Xeon 6730P 2.5GHz 32-core 250W Processor for HPE |
| 2 | memory capacity ≥ 512 GB | all 3 | Unverified | | | largest module is 256 GB (P90550-B21 / P73447-F21 / P73447-B21); total depends on module count |
| 2 | memory max_capacity ≥ 4 TB | all 3 | Unverified | | | no memory max_capacity value found (stated in the overview text, not a SKU row) |
| 3 | storage count ≥ 4 | all 3 | Unverified | | | no storage count value found (bay count is in chassis text) |
| 3 | storage capacity ≥ 3.84 TB (NVMe) | DL380 Gen11 | Meets | P70392-B21 | a50004307enw p.53 | HPE 3.84TB NVMe Gen5 High Performance Read Intensive E3S EC1 PS1010 SSD |
| 3 | storage capacity ≥ 3.84 TB (NVMe) | DL380 Gen12 | Meets | P70392-B21 | a00073551enw p.54 | HPE 3.84TB NVMe Gen5 High Performance Read Intensive E3S EC1 PS1010 SSD |
| 3 | storage capacity ≥ 3.84 TB (NVMe) | DL380a Gen12 | Meets | P63833-B21 | a00047453enw p.24 | HPE 3.84TB NVMe Gen4 High Performance Read Intensive SFF BC U.3 CM7 SSD |
| 4 | raid cache ≥ 4 GB | DL380 Gen11 | Meets | P58335-B21 | a50004307enw p.69 | HPE MR408i-o Gen11 x8 Lanes 4GB Cache OCP SPDM Storage Controller |
| 4 | raid cache ≥ 4 GB | DL380 Gen12 | Meets | P58335-B21 | a00073551enw p.49 | HPE MR408i-o Gen11 x8 Lanes 4GB Cache OCP SPDM Storage Controller |
| 4 | raid cache ≥ 4 GB | DL380a Gen12 | Meets | P47781-B21 | a00047453enw p.19 | HPE MR416i-o Gen11 x16 Lanes 8GB Cache OCP SPDM Storage Controller |
| 4 | raid level = 1 | DL380 Gen12 | Meets | S3Q19A | a00073551enw p.59 | Intel Virtual RAID on CPU RAID 1 FIO Software for HPE |
| 4 | raid level = 0, 1, 5, 6, 10 (others) | all 3 | Unverified | | | no SKU row names RAID n; check the controller's supported RAID levels in the QuickSpecs text |
| 5 | nic ports ≥ 4 + speed ≥ 25 Gb/s | DL380 Gen11 | Meets | P08458-B21 | a50004307enw p.57 | Intel E810-XXVDA4 Ethernet 10/25Gb 4-port SFP28 Adapter for HPE |
| 5 | nic ports ≥ 4 + speed ≥ 25 Gb/s | DL380 Gen12 | Meets | P26269-B21 | a00073551enw p.73 | BCM 57504 10/25GbE 4p SFP28 (compact table) |
| 5 | nic ports ≥ 4 + speed ≥ 25 Gb/s | DL380a Gen12 | Meets | P08458-B21 | a00047453enw p.25 | Intel E810-XXVDA4 Ethernet 10/25Gb 4-port SFP28 Adapter for HPE |
| 6 | hba ports ≥ 2 + speed ≥ 32 Gb/s | DL380 Gen11 | Meets | R2E09A | a50004307enw p.71 | HPE SN1610Q 32Gb 2-port Fibre Channel Host Bus Adapter |
| 6 | hba ports ≥ 2 + speed ≥ 32 Gb/s | DL380 Gen12 | Meets | S4S01A | a00073551enw p.62 | HPE SN1620E 32Gb 2p FC SecureHBA |
| 6 | hba ports ≥ 2 + speed ≥ 32 Gb/s | DL380a Gen12 | Meets | S4S01A | a00047453enw p.27 | HPE SN1620E 32Gb 2p FC SecureHBA |
| 7 | gpu memory ≥ 48 GB | all 3 | Meets | S2L70C | a50004307enw p.64 / a00073551enw p.64 / a00047453enw p.18 | NVIDIA L40S 48GB PCIe Accelerator |
| 8 | psu power ≥ 1600 W | DL380 Gen11 | Meets | P17023-B21 | a50004307enw p.41 | HPE 1600W Flex Slot -48VDC Hot Plug Power Supply Kit |
| 8 | psu power ≥ 1600 W | DL380 Gen12 | Meets | P17023-B21 | a00073551enw p.66 | HPE 1600W Flex Slot -48VDC Hot Plug Power Supply Kit |
| 8 | psu power ≥ 1600 W | DL380a Gen12 | Meets | P67252-B21 | a00047453enw p.21 | HPE 2400W M-CRPS Titanium Hot Plug Power Supply Kit |
| 9 | rack height ≤ 2U | DL380 Gen11 | Meets | P50400-B21 | a50004307enw p.41 | HPE Gen11 2U Bezel Kit |
| 9 | rack height ≤ 2U | DL380 Gen12 | Meets | P50400-B21 | a00073551enw p.67 | HPE Gen11 2U Bezel Kit |
| 9 | rack height ≤ 2U | DL380a Gen12 | **Cannot meet** | P74911-B21 | a00047453enw p.28 | HPE ProLiant Compute DL380a Gen12 4U Bezel Kit (correct: the DL380a is 4U) |
| 10 | warranty years ≥ 3 | DL380 Gen11 | Meets | H93G4E | a50004307enw p.73 | HPE 3 Year Tech Care Essential DL380 Gen11 HW Service |
| 10 | warranty years ≥ 3 | DL380 Gen12, DL380a Gen12 | Unverified | | | no warranty rows (the Gen12 docs list no Tech Care SKUs) |

When both constraints of a line meet on the same SKU, they share one row above. The app shows one row per constraint.

## Platform × line matrix: whole library (17 files)

Each cell holds the worst verdict over the line's constraints, the same rule as the app's **Compare platforms** view:
M = Meets on every constraint, **C** = at least one Cannot meet, U = otherwise at least one Unverified.

| Line | DL145 G11 | DL320 G11 | DL320 G12 | DL325 G11 | DL325 G12 | DL345 G11 | DL345 G12 | DL360 G11 | DL360 G12 | DL365 G11 | DL380 G11 | DL380 G12 | DL380a G12 | DL384 G12 | DL385 G11 | XD685 | XD690 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 CPU | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U |
| 2 Memory | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U |
| 3 NVMe | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U |
| 4 RAID | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U | U |
| 5 NIC | M | M | M | M | M | M | M | M | M | M | M | M | M | **C** | M | **C** | **C** |
| 6 FC HBA | U | M | M | M | M | M | M | M | M | M | M | M | M | U | M | U | U |
| 7 GPU | M | M | M | **C** | **C** | **C** | M | **C** | **C** | M | M | M | M | U | M | M | M |
| 8 PSU | **C** | M | M | M | M | M | M | M | M | M | M | M | M | M | M | M | U |
| 9 Rack U | M | M | M | M | M | M | M | M | M | M | M | M | **C** | U | M | U | U |
| 10 Warranty | U | M | U | M | U | M | U | M | U | M | M | U | U | U | M | U | U |
| Meets | 3/10 | 6/10 | 5/10 | 5/10 | 4/10 | 5/10 | 5/10 | 5/10 | 4/10 | 6/10 | 6/10 | 5/10 | 4/10 | 1/10 | 6/10 | 2/10 | 1/10 |

Read the matrix this way:

- Lines 1 to 4 are Unverified everywhere. Each asks for a count or total (2 sockets, 4 TB max memory, 4 drives, RAID 5)
  that QuickSpecs states in chassis or controller prose, not in a SKU row. The per-constraint verdicts still cite the
  CPU, drive and controller SKUs that meet the clock, cores, capacity and cache.
- Line 1 on the AMD platforms (DL325/345/365/385, DL145, XD685): the line names Intel without `setara`, so EPYC fits
  are Unverified "not confirmed Intel", with their SKUs listed.
- Line 5 Cannot meet on DL384 Gen12, XD685 and XD690: none of their listed cards has 4 ports at 25 Gb or more.
- Line 7 Cannot meet on DL325/345 Gen11, DL325 Gen12 and DL360 Gen11/Gen12: the largest GPU listed is an L4 with 24 GB.
- Line 8 Cannot meet on DL145 Gen11: its largest power supply is 1000 W.
- Line 9 Cannot meet on DL380a Gen12: it is a 4U chassis.
- Line 10 is Unverified on Gen12 and XD files: they list Compute Ops Management SaaS terms, which are not counted as
  warranty, but no Tech Care SKUs.

## Issues found and fixed

Each fix has a regression test and its own commit.

| Issue seen on real files | Fix | Test |
|---|---|---|
| A cover that names no model (an image or a tagline) left the platform as the file stem; short DL360 Gen12 doc | Platform read from the first of the first 3 readable pages that names one | `rows::tests::platform_from_compute_title_or_next_page_header` |
| `1600W -48VDC Power Cable Lug Kit` was the top PSU Meets; `Compute Ops Management 3-year SaaS` was the top warranty Meets; `2x Type-p NVMe Cable Kit` gave a storage count; `8GB Cache ... Storage Controller` had no RAID cache; `3-year Warranty ... HDD` counted as warranty | Row values are typed by the row's product kind (HBA, GPU, RAID/controller, CPU, memory, storage, PSU, NIC, Tech Care). Accessories carry no values, and a bare `2x` is never a count | `rows::tests::row_attrs_follow_the_product_kind` |
| `4 port 25 GbE` met with a 4-port **1Gb** card plus a separate 2-port 25Gb card; `NVMe SSD 3.84 TB` met with a SATA SSD; RAID 0/5/6/10 showed Cannot meet with a software RAID 1 SKU as nearest | One part must meet every value the line asks of that component and that the row states. A named storage interface must be on the row. A RAID level no SKU row names is Unverified | `one_part_must_meet_the_whole_line`, `raid_level_missing_from_sku_rows_is_unverified_not_cannot_meet` |
| Compact tables (`BCM 57504 10/25GbE 4p`, `SN1620E 32Gb 2p FC`) had no port count | `2p`/`4p` read as ports on NIC and HBA rows | `rows::tests::row_attrs_follow_the_product_kind` |

The index cache version went up with each change, so an old cache is rebuilt on the next run.

## Known gaps (not fixed here)

- Socket count, drive bay count and maximum memory live in QuickSpecs prose, not in SKU rows, so those constraints stay
  Unverified.
- `Rack U` cites a bezel or rail kit that states the chassis height. The kit is a correct citation of the height, but
  it is not the server SKU.
- A description wrapped onto a second line keeps only its first line.
