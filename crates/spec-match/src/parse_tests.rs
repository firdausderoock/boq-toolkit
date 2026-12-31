use super::*;
use Op::*;
use Unit::*;

type Want = (Component, &'static str, Op, f64, Option<f64>, Unit);

fn cs(line: &str) -> Vec<Constraint> {
    match parse_line(line) {
        Parsed::Constraints(c) => c,
        u => panic!("{line:?} -> {u:?}"),
    }
}

fn check(line: &str, want: &[Want]) {
    let got: Vec<Want> = cs(line)
        .iter()
        .map(|c| (c.component, c.attr, c.op, c.value, c.value_hi, c.unit))
        .collect();
    assert_eq!(got, want, "{line}");
}

#[test]
fn operators_ge() {
    check(
        "Prosesor min. 2 x Intel Xeon 2.4 GHz, minimal 16 core per prosesor",
        &[
            (Cpu, "count", Ge, 2.0, None, Count),
            (Cpu, "clock", Ge, 2.4, None, Ghz),
            (Cpu, "cores", Ge, 16.0, None, Core),
        ],
    );
    check(
        "Hot-plug redundant power supply min. 800W",
        &[(Psu, "power", Ge, 800.0, None, W)],
    );
    check(
        "Kapasitas memori RAM sekurang-kurangnya 256 GB",
        &[(Memory, "capacity", Ge, 256.0, None, Gb)],
    );
    check(
        "Memori 1.000 GB atau lebih",
        &[(Memory, "capacity", Ge, 1000.0, None, Gb)],
    );
    check(
        "Jumlah core prosesor minimum 32 core",
        &[(Cpu, "cores", Ge, 32.0, None, Core)],
    );
}

#[test]
fn operators_le() {
    check(
        "Konsumsi daya PSU maks. 1.000 W",
        &[(Psu, "power", Le, 1000.0, None, W)],
    );
    check(
        "Tinggi rack tidak lebih dari 2U",
        &[(Rack, "height", Le, 2.0, None, U)],
    );
    check(
        "GPU maksimal 2 unit per server",
        &[(Gpu, "count", Le, 2.0, None, Count)],
    );
}

#[test]
fn ranges() {
    check(
        "SSD antara 480–960 GB",
        &[(Storage, "capacity", Range, 480.0, Some(960.0), Gb)],
    );
    check(
        "Prosesor antara 24 - 32 core",
        &[(Cpu, "cores", Range, 24.0, Some(32.0), Core)],
    );
    check(
        "Clock prosesor antara 2,1 GHz – 3,0 GHz",
        &[(Cpu, "clock", Range, 2.1, Some(3.0), Ghz)],
    );
    check(
        "Prosesor antara 16 s/d 32 core",
        &[(Cpu, "cores", Range, 16.0, Some(32.0), Core)],
    );
    check(
        "Tinggi rak antara 1U – 2U",
        &[(Rack, "height", Range, 1.0, Some(2.0), U)],
    );
}

fn cores_16_32(line: &str) {
    check(line, &[(Cpu, "cores", Range, 16.0, Some(32.0), Core)]);
}

#[test]
fn range_en_dash_without_antara() {
    cores_16_32("Prosesor 16–32 core");
    check(
        "Prosesor 24 – 32 core",
        &[(Cpu, "cores", Range, 24.0, Some(32.0), Core)],
    );
}

#[test]
fn range_hyphen() {
    cores_16_32("Prosesor 16-32 core");
    cores_16_32("Prosesor 16 - 32 core");
}

#[test]
fn range_em_dash() {
    cores_16_32("Prosesor 16 — 32 core");
}

#[test]
fn range_s_slash_d() {
    check(
        "Memori 256 s/d 512 GB",
        &[(Memory, "capacity", Range, 256.0, Some(512.0), Gb)],
    );
    check(
        "Garansi 3 s/d 5 tahun",
        &[(Warranty, "years", Range, 3.0, Some(5.0), Year)],
    );
    // the bare low end is read with the high end's unit: 800, not 0.8
    check(
        "Power supply 800 s/d 1.600 W",
        &[(Psu, "power", Range, 800.0, Some(1600.0), W)],
    );
    check(
        "Memori 1.024 s/d 2.048 GB",
        &[(Memory, "capacity", Range, 1024.0, Some(2048.0), Gb)],
    );
}

#[test]
fn range_sd() {
    check(
        "Memori 256GB sd 512GB",
        &[(Memory, "capacity", Range, 256.0, Some(512.0), Gb)],
    );
}

#[test]
fn range_s_dot_d() {
    check(
        "Memori 256 GB s.d. 512 GB",
        &[(Memory, "capacity", Range, 256.0, Some(512.0), Gb)],
    );
}

#[test]
fn range_sampai_is_not_expandable_to() {
    cores_16_32("Prosesor 16 sampai 32 core");
    cores_16_32("Prosesor 16 sampai dengan 32 core");
    cores_16_32("Prosesor 16 hingga 32 core");
}

#[test]
fn range_unit_on_both_ends() {
    check(
        "Tinggi rak 1U – 2U",
        &[(Rack, "height", Range, 1.0, Some(2.0), U)],
    );
    check(
        "Clock 2,4 GHz – 3,0 GHz",
        &[(Cpu, "clock", Range, 2.4, Some(3.0), Ghz)],
    );
    // mixed byte units end in the high end's unit
    check(
        "Memori 512 GB – 2 TB",
        &[(Memory, "capacity", Range, 0.512, Some(2.0), Tb)],
    );
    // without `antara` falling ends are not a range: the first number is a model, not a bound
    check(
        "Intel Xeon 6430 - 32 core",
        &[(Cpu, "cores", Eq, 32.0, None, Core)],
    );
    check(
        "RAID 1 - 4 GB cache",
        &[
            (Raid, "level", Eq, 1.0, None, Level),
            (Raid, "cache", Eq, 4.0, None, Gb),
        ],
    );
}

#[test]
fn range_needs_a_unit_and_keeps_hingga_expandable() {
    assert_eq!(
        parse_line("Suhu operasi 10 - 35 derajat"),
        Parsed::Unparsed { reason: NOT_PARSED }
    );
    check(
        "Memori 512 GB hingga 4 TB",
        &[
            (Memory, "capacity", Eq, 512.0, None, Gb),
            (Memory, "max_capacity", Ge, 4.0, None, Tb),
        ],
    );
    check(
        "Memori dapat ditingkatkan hingga 4 TB",
        &[(Memory, "max_capacity", Ge, 4.0, None, Tb)],
    );
    // different units are two constraints, not a range
    check(
        "NIC 2 port - 25 GbE",
        &[
            (Nic, "ports", Eq, 2.0, None, Port),
            (Nic, "speed", Eq, 25.0, None, Gbps),
        ],
    );
}

#[test]
fn equivalent_flag() {
    let c = cs("Kecepatan prosesor sekurang-kurangnya 2,4 GHz atau setara");
    assert!(c[0].equivalent_ok && c[0].value == 2.4 && c[0].op == Ge);
    assert!(cs("Intel Xeon Gold 16 core setara")[0].equivalent_ok);
    assert!(!cs("Prosesor 16 core")[0].equivalent_ok);
}

#[test]
fn numbers_and_decimal_units() {
    check(
        "Memori minimal 512 GB DDR5 ECC, dapat ditingkatkan hingga 4 TB",
        &[
            (Memory, "capacity", Ge, 512.0, None, Gb),
            (Memory, "max_capacity", Ge, 4.0, None, Tb),
        ],
    );
    check(
        "Storage 8 x 2,4 TB SAS HDD 10K",
        &[
            (Storage, "count", Eq, 8.0, None, Count),
            (Storage, "capacity", Eq, 2.4, None, Tb),
        ],
    );
    check(
        "Catu daya 2 x 1.600 W Titanium",
        &[
            (Psu, "count", Eq, 2.0, None, Count),
            (Psu, "power", Eq, 1600.0, None, W),
        ],
    );
    check(
        "NVMe SSD 3.84 TB minimal 4 buah",
        &[
            (Storage, "capacity", Eq, 3.84, None, Tb),
            (Storage, "count", Ge, 4.0, None, Count),
        ],
    );
    check(
        "Memori RAM 1.024 GB",
        &[(Memory, "capacity", Eq, 1024.0, None, Gb)],
    );
    check("Prosesor 3.000 GHz", &[(Cpu, "clock", Eq, 3.0, None, Ghz)]);
    let c = cs("Memori 64 GB");
    assert_eq!(c[0].note, Some("decimal units: 1 TB = 1000 GB"));
    assert_eq!(cs("PSU 800 W")[0].note, None);
}

#[test]
fn network_and_hba() {
    check(
        "NIC 4 port 10GbE",
        &[
            (Nic, "ports", Eq, 4.0, None, Port),
            (Nic, "speed", Eq, 10.0, None, Gbps),
        ],
    );
    check(
        "Port LAN 1 GbE sebanyak 4 port",
        &[
            (Nic, "speed", Eq, 1.0, None, Gbps),
            (Nic, "ports", Eq, 4.0, None, Port),
        ],
    );
    check(
        "HBA FC 2 port 32 Gb/s",
        &[
            (Hba, "ports", Eq, 2.0, None, Port),
            (Hba, "speed", Eq, 32.0, None, Gbps),
        ],
    );
    check(
        "Fibre Channel HBA minimal 16 Gb dual port",
        &[(Hba, "speed", Ge, 16.0, None, Gbps)],
    );
    check(
        "Ethernet adapter 25 Gbps minimal 2 port",
        &[
            (Nic, "speed", Eq, 25.0, None, Gbps),
            (Nic, "ports", Ge, 2.0, None, Port),
        ],
    );
}

#[test]
fn raid_gpu_rack_warranty() {
    check(
        "RAID controller mendukung RAID 0, 1, 5, 6, 10 dengan cache min. 4 GB",
        &[
            (Raid, "level", Eq, 0.0, None, Level),
            (Raid, "level", Eq, 1.0, None, Level),
            (Raid, "level", Eq, 5.0, None, Level),
            (Raid, "level", Eq, 6.0, None, Level),
            (Raid, "level", Eq, 10.0, None, Level),
            (Raid, "cache", Ge, 4.0, None, Gb),
        ],
    );
    check(
        "GPU minimal 1 buah dengan memori 48 GB",
        &[
            (Gpu, "count", Ge, 1.0, None, Count),
            (Gpu, "memory", Ge, 48.0, None, Gb),
        ],
    );
    check("Rak 2U rackmount", &[(Rack, "height", Eq, 2.0, None, U)]);
    check(
        "Garansi 3 (tiga) tahun parts, labor dan onsite",
        &[(Warranty, "years", Eq, 3.0, None, Year)],
    );
    check(
        "Warranty minimal 5 tahun",
        &[(Warranty, "years", Ge, 5.0, None, Year)],
    );
}

#[test]
fn dan_splits_and_rebinds_each_part() {
    check(
        "SSD minimal 960 GB dan RAID cache minimal 4 GB",
        &[
            (Storage, "capacity", Ge, 960.0, None, Gb),
            (Raid, "cache", Ge, 4.0, None, Gb),
        ],
    );
    check(
        "Power supply minimal 800 W dan garansi 3 tahun",
        &[
            (Psu, "power", Ge, 800.0, None, W),
            (Warranty, "years", Ge, 3.0, None, Year),
        ],
    );
    check(
        "Garansi 3 tahun dan power supply minimal 800 W",
        &[
            (Warranty, "years", Eq, 3.0, None, Year),
            (Psu, "power", Ge, 800.0, None, W),
        ],
    );
    check(
        "Prosesor minimal 2,4 GHz dan minimal 16 core",
        &[
            (Cpu, "clock", Ge, 2.4, None, Ghz),
            (Cpu, "cores", Ge, 16.0, None, Core),
        ],
    );
    // no component word in the clause: the unit picks it, never the previous clause's component
    check(
        "Power supply minimal 800 W, 3 tahun",
        &[
            (Psu, "power", Ge, 800.0, None, W),
            (Warranty, "years", Eq, 3.0, None, Year),
        ],
    );
    check(
        "Garansi 3 tahun, 800 W",
        &[
            (Warranty, "years", Eq, 3.0, None, Year),
            (Psu, "power", Eq, 800.0, None, W),
        ],
    );
    // `antara X dan Y` stays one range; `hingga` does not carry over `dan`
    check(
        "SSD antara 480 dan 960 GB",
        &[(Storage, "capacity", Range, 480.0, Some(960.0), Gb)],
    );
    check(
        "Memori hingga 4 TB dan SSD 960 GB",
        &[
            (Memory, "max_capacity", Ge, 4.0, None, Tb),
            (Storage, "capacity", Eq, 960.0, None, Gb),
        ],
    );
}

#[test]
fn turbo_clock_is_not_a_base_clock() {
    let base = |line| check(line, &[(Cpu, "clock", Ge, 2.4, None, Ghz)]);
    base("Prosesor min. 2,4 GHz / 3,8 GHz turbo");
    base("Prosesor min. 2,4 GHz (turbo 3,8 GHz)");
    base("Prosesor min. 2,4 GHz, max turbo 3,8 GHz");
    base("Prosesor min. 2,4 GHz / boost 3,8 GHz");
    // turbo-only line: Unverified, never a base-clock constraint
    assert_eq!(
        parse_line("Prosesor turbo boost 3,8 GHz"),
        Parsed::Unparsed { reason: NOT_PARSED }
    );
    // `/` between two values with units is two clauses; inside `10/25 GbE` or `Gb/s` it is not
    check(
        "Prosesor min. 2,4 GHz / 16 core",
        &[
            (Cpu, "clock", Ge, 2.4, None, Ghz),
            (Cpu, "cores", Ge, 16.0, None, Core),
        ],
    );
    check(
        "NIC 10/25 GbE 2 port",
        &[
            (Nic, "speed", Eq, 25.0, None, Gbps),
            (Nic, "ports", Eq, 2.0, None, Port),
        ],
    );
}

#[test]
fn maksimal_memory_after_minimal_is_expandable_to() {
    check(
        "Memori minimal 256 GB maksimal 2 TB",
        &[
            (Memory, "capacity", Ge, 256.0, None, Gb),
            (Memory, "max_capacity", Ge, 2.0, None, Tb),
        ],
    );
    check(
        "Memori minimal 256 GB, maks. 2 TB",
        &[
            (Memory, "capacity", Ge, 256.0, None, Gb),
            (Memory, "max_capacity", Ge, 2.0, None, Tb),
        ],
    );
    // alone it is still a cap; other components keep `maksimal` as ≤
    check(
        "Memori maksimal 2 TB",
        &[(Memory, "capacity", Le, 2.0, None, Tb)],
    );
    check(
        "Prosesor minimal 2.4 GHz, maksimal 270 W TDP",
        &[
            (Cpu, "clock", Ge, 2.4, None, Ghz),
            (Cpu, "power", Le, 270.0, None, W),
        ],
    );
}

#[test]
fn operator_symbols() {
    let ge = |line| check(line, &[(Cpu, "clock", Ge, 2.4, None, Ghz)]);
    ge("Prosesor ≥ 2,4 GHz");
    ge("Prosesor >= 2,4 GHz");
    ge("Prosesor ≥2,4 GHz");
    let le = |line| check(line, &[(Psu, "power", Le, 1600.0, None, W)]);
    le("Power supply ≤ 1.600 W");
    le("Power supply <= 1.600 W");
}

#[test]
fn spelled_processor_count() {
    check(
        "Prosesor minimal 2 (dua) prosesor",
        &[(Cpu, "count", Ge, 2.0, None, Count)],
    );
    check(
        "Jumlah prosesor minimal 2 (dua) prosesor, masing-masing minimal 16 (enam belas) core",
        &[
            (Cpu, "count", Ge, 2.0, None, Count),
            (Cpu, "cores", Ge, 16.0, None, Core),
        ],
    );
    check(
        "Prosesor minimal 2 (dua) buah",
        &[(Cpu, "count", Ge, 2.0, None, Count)],
    );
    check(
        "Server dengan memori 512 GB dan 2 processor",
        &[
            (Memory, "capacity", Eq, 512.0, None, Gb),
            (Cpu, "count", Eq, 2.0, None, Count),
        ],
    );
    // a model number before `processor` is not a count
    check(
        "Intel Xeon 6430 processor 32 core",
        &[(Cpu, "cores", Eq, 32.0, None, Core)],
    );
}

#[test]
fn unparseable_line_is_kept_unverified() {
    let lines = parse(
        "Penyedia wajib memberikan dukungan teknis selama masa kontrak\n\n  Memori 64 GB  \n",
    );
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0].text,
        "Penyedia wajib memberikan dukungan teknis selama masa kontrak"
    );
    assert_eq!(lines[0].parsed, Parsed::Unparsed { reason: NOT_PARSED });
    assert_eq!(lines[1].text, "Memori 64 GB");
    assert!(matches!(&lines[1].parsed, Parsed::Constraints(c) if c[0].raw == "Memori 64 GB"));
}

fn ambiguous(line: &str) {
    assert_eq!(
        parse_line(line),
        Parsed::Unparsed { reason: AMBIGUOUS },
        "{line}"
    );
}

#[test]
fn comma_thousands_before_w_gb_and_counts() {
    let psu = |line, w| check(line, &[(Psu, "power", Ge, w, None, W)]);
    psu("Power supply minimal 1,000 W", 1000.0);
    psu("Power supply minimal 1,600 W", 1600.0);
    psu("Power supply minimal 2,000W", 2000.0);
    psu("Power supply minimal 1,000,000 W", 1_000_000.0);
    check(
        "Memori minimal 1,024 GB",
        &[(Memory, "capacity", Ge, 1024.0, None, Gb)],
    );
    // just outside: 2 or 4 digits after the comma is a decimal
    psu("Power supply minimal 1,60 W", 1.6);
    psu("Power supply minimal 1,6000 W", 1.6);
    // both marks: the last one is the decimal mark
    psu("Power supply minimal 1,000.5 W", 1000.5);
    psu("Power supply minimal 1.000,5 W", 1000.5);
}

#[test]
fn comma_decimals_stay_decimals() {
    check(
        "Prosesor minimal 2,4 GHz",
        &[(Cpu, "clock", Ge, 2.4, None, Ghz)],
    );
    check(
        "SSD minimal 3,84 TB",
        &[(Storage, "capacity", Ge, 3.84, None, Tb)],
    );
    check(
        "SSD minimal 1,5 TB",
        &[(Storage, "capacity", Ge, 1.5, None, Tb)],
    );
    // 3-digit groups before GHz are decimals, as with `.`
    check(
        "Prosesor minimal 2,400 GHz",
        &[(Cpu, "clock", Ge, 2.4, None, Ghz)],
    );
}

#[test]
fn three_digit_group_before_other_units_is_ambiguous() {
    // 3.84 TB or 3840 TB: no Meets on a value the line may not state
    ambiguous("SSD minimal 3,840 TB");
    ambiguous("SSD minimal 3.840 TB");
    ambiguous("NIC minimal 2,500 GbE");
    ambiguous("Memori 256 GB s/d 1,536 TB");
}

#[test]
fn space_thousands_are_ambiguous_never_zero() {
    ambiguous("Power supply minimal 1 000 W");
    ambiguous("Power supply minimal 1 000W");
    ambiguous("Memori minimal 2 048 GB");
    ambiguous("Power supply 2 800 W");
    // just outside: a 2- or 4-digit second number is a separate value
    check("SSD 8 2,4 TB", &[(Storage, "capacity", Eq, 2.4, None, Tb)]);
    check(
        "Power supply 2 1600 W",
        &[(Psu, "power", Eq, 1600.0, None, W)],
    );
    check(
        "Garansi 3 tahun",
        &[(Warranty, "years", Eq, 3.0, None, Year)],
    );
}

#[test]
fn no_break_spaces_are_spaces() {
    check(
        "Prosesor minimal 2,4\u{a0}GHz",
        &[(Cpu, "clock", Ge, 2.4, None, Ghz)],
    );
    check(
        "Power supply minimal 1.000\u{a0}W",
        &[(Psu, "power", Ge, 1000.0, None, W)],
    );
    check(
        "Power supply minimal 800\u{202f}W",
        &[(Psu, "power", Ge, 800.0, None, W)],
    );
    ambiguous("Power supply minimal 1\u{a0}000 W");
    ambiguous("Power supply minimal 1\u{202f}000\u{a0}W");
    assert!(
        matches!(&parse_line("PSU\u{a0}800\u{a0}W"), Parsed::Constraints(c) if c[0].raw == "PSU 800 W")
    );
}
