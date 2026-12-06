# HWIDChecker collection reference

Read this file first when changing collection or planning a new identifier. Every collection change must update this reference in the same commit. It describes the current Rust providers, displayed fields, sources, masking and limits; examples are fabricated, never copied from a machine capture.

## Global behavior

- **Deep hardware information (WP-0C).** `deep_hardware_information` defaults OFF in the same LocalAppData settings JSON as Auto Update, uses the existing atomic writer, preserves the updater/unknown keys and retains the old value on save failure. Invalid deep values default OFF and record an error without discarding a valid updater preference. The native sidebar toggle applies only to the next scan. GUI startup/Refresh, Old View and ordinary full/filtered `--dump` snapshot the option into `CollectionOptions`/`Ctx`; baseline `collect_all`, `Ctx::new()` and `--time` remain explicitly OFF. OFF adds no deep text and preserves hardware bodies byte-for-byte, alongside WP-0B's independent presence guidance.
- **Deep outcome (WP-1B/1C client-only implementation).** ON consults the cached advisory detection. Blocking MUST_GATE/SHOULD_GATE evidence takes precedence over source absence and shows `Cannot read deep hardware data right now: {names} is running.` Unknown shows `Cannot read deep hardware data right now: anti-cheat status could not be verified.` A clear gate, including DONT_GATE-only presence, may request the PawnIO source only when RAM is selected. No module read keeps `Deep data unavailable on this system.` A completed read gives `Deep hardware data read from PawnIO.`; incomplete fields/slots give `Deep hardware data partially available (PawnIO).` A failed PawnIO setup shows `SPD (driver-read, PawnIO): Unavailable (PawnIO setup failed ...)`. There is no runtime download. Existing user-mode providers always run. **Live bring-up is pending: the read path was tested only against a fake device, and the embedded setup has not been run yet.**
- **Deep message placement and title limits.** The outcome follows SYSTEM INFORMATION's fields/errors and anti-cheat guidance, using the ordinary collected bodies for view, Copy, Old View and TXT export. A RAM-only dump puts the outcome after RAM's ordinary body; refusals also show `SPD (driver): Skipped - anti-cheat detected ({names})` or `SPD (driver): Skipped - anti-cheat status unavailable`. Full reports preserve the legacy RAM table and may append the independent SPD block below it. Names include every blocker and exclude DONT_GATE entries. A recognized executable stem that exactly matches a sample title after case/alphanumeric normalization yields `Game / Anti-cheat`; shared service/launcher evidence and ambiguous or abbreviated executable names never establish an active title. Otherwise the database AC name is used and samples appear as `Associated games ({AC}; active title unknown):` followed by one `├── {title}` child per sample title (last `└──`). Status/game text is unmarked context; only validated SPD serials add identifiers. Gate errors remain in diagnostics, including fresh gate failures after the advisory snapshot.
- **PawnIO session limits.** RAM's once-per-collection snapshot is acquired by the coordinator before selected providers start, so SYSTEM INFORMATION and RAM see the same result. Non-RAM filters, OFF and blocked/unknown gates never access the package/device. The official signed PawnIO 2.2.0 setup and i801 0.2.11 module are embedded in the exe and pinned by SHA-256. The module's size and hash are checked in memory before its bytes go to the module-load IOCTL (a new file-object VM); it is never written to disk. If `\Device\PawnIO` already opens, that existing install is used and never installed or uninstalled by the app. Otherwise, after a fresh gate check, the app writes an ownership marker and the setup to `%ProgramData%\HWIDChecker\pawnio\`, checks the written setup's SHA-256 and Authenticode signature while holding a handle that blocks changes, runs `PawnIO_setup.exe -install -silent` (60 s bound), waits up to 10 s for the device, reads, then runs `-uninstall -silent` and deletes the marker. The uninstall runs from a drop guard on every return path. It is skipped when a request could not be drained; then the marker stays. At every app start, an existing marker triggers the silent uninstall. A failed page restore returns the real SMBus error (and is recorded) but never quarantines. If the i801 reports SPD Write Disable, DDR5 page selects (and the restore) use a read-flagged SMBus Process Call to MR11 instead of a byte write, and MR11 plus the write-protection state are recorded ([research](../../docs/research/2026-10-28-ddr5-spd-intel-write-protect.md)). Every page select is read back; a mismatch gives `DDR5 SPD page select was not honored ...` and no data is read. When RAM shows a specific `SPD ... Unavailable (reason)` line, the generic `Deep data unavailable on this system.` line is left out there. Fresh read-only anti-cheat checks precede device open, module initialization and every slot. One global upstream SMBus mutex serializes access; a busy/abandoned mutex refuses the session. Eight standard addresses, at most 1,024 bytes per slot; no arbitrary SMBus scan or EEPROM programming. Caller budget is ten seconds plus a 500 ms page/cancellation cleanup allowance. Pending IOCTLs have a 250 ms wait and 250 ms cancellation drain. An undrained request retains its buffers/handle and blocks further reads in this process, with the cleanup-incomplete/reboot message. Synchronous kernel dispatch can outlive the caller; no unload/success guarantee is made in that case. Not implemented: a separate crash-guard process, a `--prepare-kernel-reader` switch, an ACL-protected staging folder and persisted quarantine.
- **WP-0C verification limits.** Fabricated inline checks cover default OFF bytes, ON/no-source, MUST_GATE/SHOULD_GATE/DONT_GATE/mixed and failed-layer outcomes, title context, filtered placement, masking and persisted-key/save-failure boundaries. The native control check on 2026-10-07 exercised Enter/Space/click, saved reload, no scan on toggle, immutable option snapshots, locked-file save failure and full-caption fit at minimum size at 100/125/150/175/200 percent DPI. This session was not elevated: actual elevated startup/Refresh/Old View/Copy/TXT collection and clear-gate dumps, and owner-started AC/title/version refusal cases remain unverified. WP-0C adds no second detector pass or hardware transaction; no full-scan timing claim is made.

- **Settings and startup updates.** Auto Update stores `check_updates_on_start` in `%LOCALAPPDATA%\HWIDChecker\settings.json`, with directory creation as needed. On startup, if the new file is absent, the legacy `HWIDChecker.settings.json` beside the exe is copied there before its old copy is deleted; migration failures are recorded without crashing. Existing new settings win. The default is off; enabling it only checks on start and shows the footer update notice. This setting does not change hardware collection or export locations.
- **Administrator only.** The manifest requires elevation; the entrypoint also rejects a non-admin process before collection. A non-admin launch may start, but collection need not work; do not add non-admin fallbacks or change handles for that purpose. Each section below inherits this requirement. Prefer firmware tables, device protocol commands and descriptors when they preserve the existing information.
- **16 parallel sections.** [Provider order and `Ctx`](src/hw/mod.rs), [collection](src/hw/collection.rs): all selected workers start before waiting, each with a 60-second deadline from its own start. Results return in app order. Timeout replaces that section with a timeout body; late results cannot replace it. Workers are detached, so abandoning a wait does not cancel an in-flight OS call.
- **Shared snapshots, per collection.** `Ctx` lazily caches the parsed RSMB SMBIOS table, a present-device instance-ID → first SetupAPI hardware-ID map, and a separate present-instance-ID set. Successes and failures are cached. The coordinator also acquires one bounded, read-only anti-cheat snapshot before starting providers; SYSTEM INFORMATION consumes that same snapshot. Unknown results are cached and never skip current hardware providers. Filtered collections still acquire the snapshot and record its layer errors in helper diagnostics. USB and Bluetooth also perform their own SetupAPI scans. WMI connections are cached per thread and namespace, not shared across workers.
- **Values are source reports.** Firmware strings, driver replies and registry data do not prove uniqueness or authenticity. A Windows disk serial, controller serial, namespace ID, filesystem serial and partition GUID identify different layers. Preserve differing values with distinct labels.
- **Identifier means marked, not necessarily unique.** The tables' **ID** column means the provider records the value in `Section.ids`. `Out::id`, `id_value`, or `combined` with `true` supplies that marking. Unmarked names, model/part codes and status text remain visible. All values passed to these writers stay in `Section.ids`, including placeholders. Masking applies to placeholders too.
- **Mask IDs.** [Report formatting](src/report.rs) masks marked values of at least four characters, replacing ASCII letters/digits with `X` and preserving punctuation and other characters. Matching is case-sensitive at whole-token boundaries, longest values first. The raw collection remains intact; views, Copy, Old View and GUI exports use prepared masked copies. This is not complete anonymization: short IDs, unmarked names and error text can remain.
- **Exports.** GUI Export writes one UTF-8 without BOM, CRLF `.txt` next to the exe: `HWID-EXPORT-DD.MM.YYYY-HH;MM;SS.txt`, or `...-MASKED.txt` when masking is on. Same-second names overwrite. TXT uses `===== SECTION =====` headings. No JSON sidecar is written; Compare still reads older JSON exports, with TXT first and JSON second in the picker. Text comparison recognizes identifier labels directly and excludes generic values from matching; two generic values have a neutral `not unique` verdict, while a generic/real pair is changed. Compare retains its wider repeated-character rule for that verdict and matching evidence, independently of masking. Compare ignores the retired AUDIO DEVICES section and aliases old Product ID and BIOS version labels. ProcessorId is context rather than a unique-ID verdict, including in legacy JSON. Export during loading can contain `Loading...` bodies. Compare rejects `.diag.txt` files (including masked names) with the existing no-hardware-values warning; renamed diagnostics are also ignored by format.
- **Dump differs from GUI export.** `--dump <file>` writes the full unmasked report with the comprehensive header and centered section headings (93 `=` characters); it also writes `<file>.diag.txt`. Normal item separators are 40 dashes; disk separators are 50. Labels use `Label: value`, combined fields use ` | `, and table widths count UTF-16 units.
- **Tree blocks (96-column shape).** Profile SID, DHCPv6 DUID, Anti-cheat evidence, Associated games and the ARP `[Saved networks]` entries are always written as a parent `Label: value` line followed by child lines at column 0, `├── Label: value` and the last `└── Label: value` (titles and names as bare children); labels, values, marked IDs and field order are those of the former ` | `/`; `/`, ` joins. The two anti-cheat guidance sentences are separate lines. `Anti-cheat: Running or detected ({names})`, `Cannot read deep hardware data right now: {names} is running.` and `SPD (driver): Skipped - anti-cheat detected ({names})` stay one line while they fit 96 UTF-16 units; longer ones become the parent `Anti-cheat: Running or detected`, `Cannot read deep hardware data right now. Running:` or `SPD (driver): Skipped - anti-cheat detected` with one child per name. Compare strips the tree prefix, so child fields parse as before; bare children without `:` are context and dropped.
- **Old copies (compare with current).** Not a section. [Old copies](src/report/old_copies.rs) takes an unmasked Before export (TXT or JSON, parsed by Compare) and the current sections; old values are Before identifier values (Compare's identifier labels, at least 8 characters, not generic or on the shared list) that no current value carries after alphanumeric, case-folded normalization. [The registry walk](src/win/regscan.rs) reads `HKLM\SYSTEM`, `SOFTWARE`, `HARDWARE`, `BCD00000000` and every loaded `HKU` hive read-only (`KEY_READ | KEY_WOW64_64KEY`, no backup privilege, no ACL change) on parallel workers with a cancel flag and a 60 s deadline. It skips the alias keys `HKLM\SYSTEM\CurrentControlSet`, `HKU\S-1-5-18` (same hive as `.DEFAULT`) and `HKU\{SID}\Software\Classes` when `{SID}_Classes` is loaded. Matches are case-insensitive text in key names, value names and string data (each `REG_MULTI_SZ` string), and exact bytes in other data: ASCII and UTF-16LE text, GUID Windows binary layout, MAC raw bytes and its `:`/`-`/compact spellings, binary SID, even hex of 8+ digits as raw bytes plus little-endian for 8 and 16 digits. Access-denied keys and other read errors are counted separately; up to 50 locations are listed per value. `--old-copies <before-export> <output>` writes the text; values and paths are unmasked there. The `Old copies` button of Compare now runs the same search on the window's Before export and current sections and masks its text when Mask IDs is on.

### Errors and diagnostics

`E` below means the actual formatted error, not a literal output value. AD numbers refer to the local port approval ledger; behavior is documented here so that ledger is not required to understand collection.

| Convention | Current shape and meaning |
|---|---|
| AD-01 | `operation failed: 0x12345678 detail` (8 uppercase hex digits); preserve the surrounding provider text. Process helpers can include `Process timed out after {ms}ms: {exe} {args}`, `Failed to start process: {exe}`, or `Process exited with code {n}.` Caught panics retain their message inside the collection error. |
| AD-02 | `Error retrieving {SECTION} information: timed out`; provider deadline is 60 s. |
| AD-03 | An unresolved source/item failure becomes visible; a successful fallback normally leaves earlier failures in diagnostics only. Section-specific shapes are listed below. Expected unsupported/absent optional data can also stay diagnostic-only. |
| AD-46 | `{Label}: Unavailable ({E})` keeps other items intact. This is a convention, not the renderer for every failure: BIOS, USB, ARP and other providers retain their specific forms. |
| Collector error | `Error retrieving {SECTION} information: {E}` appended after any existing partial output. A timeout instead supplies a new timeout section. |
| AD-45 | The collector retains lines written before a provider error, rather than losing the section's partial data. |
| `.diag.txt` | Each section: title, `Time: {n} ms`, `Source: {source}`, then `Failed fallback: {source}: {E}` lines. A final `[helpers]` block contains recorded helper errors, including per-device failures. Source is a section-level string, not structured per-field provenance. |

Only `--dump` writes `.diag.txt`; it is a developer tool. GUI Export writes the TXT file only, with no diagnostics and no JSON file.

Diagnostics and dumps can contain identifiers in values, paths or errors. Keep real captures private; never paste their identifiers into this public file. A blank provider body displays as `No data available` in the section view/TXT export; it is not proof of hardware absence.

Fenced examples show fabricated section bodies. Optional fields illustrate their formats, not guaranteed availability on one device; trailing table padding is omitted.

### Timing reference (milliseconds)

These are order-of-magnitude observations, not guarantees or a new benchmark. The "P1 final" figures are single elevated `--time` medians from the dev PC after the P1 collection wave (2026-10-04); the local `PLANNING-LOG.md` holds the detail. Where that log has no current figure, the older direct-source research provides context only; it used serial, often warm, non-admin probes before the later additions. Parallel wall time is not the sum of section times, and shared snapshot initialization can charge time to whichever worker reaches it first.

| Section | Latest planning-log figure | Older context / current uncertainty |
|---|---|---|
| DISK DRIVES | 36 ms (P1 final, 2026-10-04); WP-C2 runs 22 to 41 ms | Per-disk 5 s budget, up to 4 disks in parallel; adds NVMe CNS 3, ATA Identify and descriptor-list queries. |
| MOTHERBOARD | No current figure | ~0.03 ms direct firmware; shared snapshot cost varies. |
| CHASSIS | 0 ms (P1 final, 2026-10-04) | ~0.03 ms before SKU addition; current timing unverified. |
| (SM)BIOS | 5 ms (P1 final, 2026-10-04) | ~4 ms before explicit WMI properties/OEM additions. |
| SYSTEM INFORMATION | 8 ms (P1 final, 2026-10-04); 85 ms before WP-A6 | ~78 ms with licensing WMI fallback; firmware-key path differs. |
| RAM MODULES | Direct type 17 merged, no new figure | ~2 ms formerly WMI; current direct timing unverified. |
| CPU | 0 ms (P1 final, 2026-10-04) | Direct path below ms resolution here; fallback still can take ~1 s. |
| TPM MODULES | 282 ms (P1 final, 2026-10-04) | ~0.3 s on one tested Intel TPM; fallback differs. |
| USB DEVICES | 9 ms (P1 final, 2026-10-04) | Descriptor strings and Container ID added; two lanes per hub, four total, 750 ms cap. |
| GPU INFO | 30 ms (P1 final, 2026-10-04) | ~30 ms with NVIDIA; other vendors/fallbacks unverified. |
| MONITOR INFORMATION | 25 ms (P1 final, 2026-10-04); 4 ms before WP-A4 | EDID extension blocks read through WMI with a 2 s section budget. |
| NETWORK ADAPTERS (NIC's) | 113 ms (P1 final, 2026-10-04) | NDIS OID read waits at most 750 ms. |
| BLUETOOTH ADAPTERS | 349 → 52 ms | ~50 ms empty-radio path, not a successful radio benchmark. |
| BATTERY | 0 ms (P1 final, 2026-10-04, desktop without battery) | Elevated desktop no-battery five-run median 0 ms (integer-ms resolution, 2026-10-04); battery-equipped timing unverified. |
| ARP INFO/CACHE | Native 2–3 ms; `arp.exe` 43 ms (2026-10-03 entry) | Milliseconds native, tens of ms process; cache varies. |

**WP-0B timing (2026-10-07).** On Windows 11 25H2 build 26200.8655, the elevated detector's three warm read-only runs took 34.13, 31.09 and 34.32 ms (median 34.13 ms), with database v1, no supported AC detected and all layers complete. Five elevated full-dump launch-to-exit medians were 431 ms before guidance integration and 515 ms after it. These include process startup/elevation overhead and ordinary scan variability; the 84 ms difference is not an isolated detector benchmark. The snapshot precedes provider timers, so `--time` alone omits its coordinator latency. Caller wait is capped at two seconds; a busy unfinished worker returns unknown immediately. Detector fixtures cover timeout, busy and panic handling; active-AC/version timing and repeated GUI Refresh remain unverified.

## DISK DRIVES

[Provider](src/hw/disk/mod.rs), [sources](src/hw/disk/sources.rs), [tree/ID conversion](src/hw/disk/formatting.rs), [storage helper](src/win/storage.rs).

```text
Device ID
--------------------------------------------------
└── PHYSICALDRIVE0
    ├── Drive: C
    │   └── Volume-SN: 7C29D4A6 | NTFS Serial: 3E81C05A7C29D4A6
    ├── Model: Samsung SSD 980 PRO 1TB
    ├── Serial: 0025_38C8_6B14_79A2.
    ├── NVMe Controller Serial: S5GXNF0R913742K
    ├── NVMe Namespace EUI-64: 002538C86B1479A2
    ├── NVMe Namespace NGUID: 6E8493F172B54CA091D8E2603F7A4B65
    ├── NVMe Namespace UUID: D197A234-51C8-4E62-9B17-A06432DF8790
    ├── Hardware ID: SCSI\DiskNVMe____Samsung_SSD_980_2B2Q
    ├── Firmware: 2B2QGXA7
    ├── Adapter Serial: S5GXNF0R913742K
    ├── UniqueId (IOCTL): 00:25:38:C8:6B:14:79:A2
    ├── UniqueId (IOCTL) decoded: <empty>
    ├── UniqueId (WMI): 30:30:32:35:33:38:43:38:36:42:31:34:37:39:41:32
    ├── UniqueId (WMI) decoded: 002538C86B1479A2
    ├── Partition Style: GPT | Disk GUID: 4E67A291-AB36-4F82-976D-C51840B79E23
    └──   Partition GUID: 80D942C7-651B-4D30-AE82-17C9B6435F28
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Device ID / `PHYSICALDRIVE{n}` | Windows physical-device path with `\\.\` removed | No | Each WMI disk; null → `Unknown Device`. |
| Drive | Associated drive letter, without colon | No | One pair per letter, sorted; empty pair when none. |
| Volume-SN | Filesystem volume serial, uppercase hex | Yes | Each mapped volume; empty placeholder unmarked when no volumes. |
| NTFS Serial | 64-bit NTFS volume serial from `FSCTL_GET_NTFS_VOLUME_DATA` (`VolumeSerialNumber`), 16 uppercase hex digits; the low 32 bits are the Volume-SN | Yes | Same line as Volume-SN, NTFS volumes on the native mapping path only (GENERIC_READ volume handle). Other file systems and the WMI fallback keep the line unchanged; a failed request is a diagnostic only. |
| Model | Windows model string | No | Always; null → `Unknown Model`. |
| Serial | Windows disk serial, trimmed | Yes | Always; null → `Unknown Serial`; empty stays empty. |
| NVMe Controller Serial | Controller SN, stripped of outer space/NUL padding | Yes | NVMe Identify succeeds with a nonempty printable ASCII serial, excluding placeholders/repeated characters. A controller serial can legitimately repeat across namespaces. |
| NVMe Namespace EUI-64 / NGUID | Namespace bytes, uppercase hex without separators | Yes | Corresponding field is neither all-zero nor all-FF and is not repeated on different disk rows; independently optional. |
| NVMe Namespace UUID | CNS 3 UUID in uppercase RFC 4122 byte order, `8-4-4-4-12` hex groups | Yes | Valid UUID from this disk's namespace descriptor list, neither all-zero nor all-FF, not repeated on different disk rows or already displayed elsewhere on the disk. |
| NVMe Identify Controller | `Unavailable ({E})` or `Empty serial` status | No | After the intact tree, only when the reported bus is NVMe and its controller request fails or returns a padded-empty serial. |
| NVMe Identify Namespace | `Unavailable ({E})` status | No | After the intact tree, only when the reported bus is NVMe and its namespace request fails. All-zero namespace fields remain absent. |
| NVMe Namespace Descriptor List | `Unavailable ({E})` status | No | After the intact tree, NVMe buses only, when CNS 3 fails or its list/association is malformed. Controller and CNS 0 fields remain. |
| Hardware ID | First SetupAPI hardware ID, or lookup error text | Yes for ID; no for error | Nonempty map match, or map-level failure. |
| Firmware | Windows firmware revision, trimmed | No | Always; empty allowed. |
| ATA Serial (Identify) | ATA words 10–19, word-byte-swapped printable ASCII, outer space/NUL padding removed | Yes | Valid ATA/SATA Identify reply with a nonempty, non-placeholder serial, excluding repeated characters and unit identities repeated on different disk rows. |
| ATA Model (Identify) / ATA Firmware (Identify) | ATA words 27–46 / 23–26, independently decoded with the same string rules | No | Corresponding string is nonempty and valid; context fields, not unit identity. |
| ATA WWN | ATA words 108–111 decoded as a 64-bit number, 16 uppercase hex digits | Yes | Words 84 and 87 have valid `01` top bits and WWN bit 8 set; value is neither zero nor all ones and is not repeated on different disk rows. |
| ATA Identify | `Unavailable ({E})` status | No | Both native ATA sources fail on an ATA/SATA bus; after the intact tree. |
| ATA field status | `{Label}: Unavailable ({E})` or `ATA Identify Serial: Empty or placeholder serial` | No | A field has malformed text, or the serial is padded-empty/a recognized placeholder. Other successful fields remain. |
| Adapter Serial | Storage-provider `AdapterSerialNumber`, trimmed; separate from Windows/controller serial | Yes | Printable, non-placeholder field from a unique provider index, corroborated by the Windows disk serial and an ATA/SATA/NVMe provider bus; after Firmware/optional ATA fields and before UniqueId details. Shared serials behind one controller are expected and retained. |
| UniqueId (IOCTL) | Selected storage identifier as colon-separated bytes | Yes | Query returns a nonempty selected identifier. |
| UniqueId (IOCTL) decoded | ASCII-compatible rendering; otherwise `<empty>` | Yes only for nonempty decoded value | With the preceding IOCTL line. |
| UniqueId (WMI) / decoded | Storage UniqueId converted to bytes / original string | Yes | Nonempty UniqueId matched by disk index. |
| Storage ID (`association`, `type`, `code set`) | Each meaningful `STORAGE_IDENTIFIER`, labelled device / logical unit, port, target device, or numeric unknown association | Yes | Full list validates; nonempty printable ASCII/UTF-8 or nonzero binary value is not already displayed on the same disk. New lines follow existing layout details in descriptor order. |
| Storage Identifiers / Storage Identifier | `Unavailable ({E})` status | No | Full-list structural failure / individual text or code-set failure; after the intact tree. Legacy-selected UniqueId and independent good fields remain. |
| Partition Style | `GPT` or `MBR` | No | Recognized layout. |
| Disk GUID / Disk Signature | GPT GUID or MBR `0x` + 8 hex digits | Yes | With layout; alternative MBR line: `Partition Style: MBR | Disk Signature: 0x6B28D941`. |
| `  Partition GUID` | GPT partition identity, in layout order | Yes | Each nonzero GPT partition GUID; label has two leading spaces. |

**Sources/order.** Inventory, path, model, Windows serial, firmware and index: `root\cimv2:Win32_DiskDrive`, selecting only `DeviceID, Model, SerialNumber, FirmwareRevision, Index, PNPDeviceID`; there is no replacement inventory source. Hardware ID: cached present SetupAPI `SPDRP_HARDWAREID`, keyed by `PNPDeviceID`. Volumes: `GetLogicalDrives` → fixed/removable `GetDriveTypeW`, `IOCTL_STORAGE_GET_DEVICE_NUMBER` plus `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`, then `GetVolumeInformationW`; ambiguous/error mappings fall back per letter to `Win32_LogicalDisk` and the `Win32_LogicalDiskToPartition` / `Win32_DiskDriveToDiskPartition` associations. This retains spanned-volume associations and every letter without replacing filesystem identity.

Storage UniqueId and Adapter Serial: `root\Microsoft\Windows\Storage:MSFT_PhysicalDisk`, selecting `DeviceId, UniqueId, AdapterSerialNumber, SerialNumber, BusType`; fields are retained independently. Added native fields require a unique Windows index matching its physical-device path; more than 256 inventory rows omit native enrichment with an implausible diagnostic. Adapter Serial additionally requires an exact trimmed disk-serial match and a native ATA/SATA/NVMe provider bus; duplicate provider indices, control characters and placeholders are diagnostic-only rejections. Bounded PowerShell `Get-PhysicalDisk` supplies only UniqueId on WMI failure (empty success does not fall back); its command and JSON parser are unchanged. GUID strings convert using mixed-endian GUID bytes; other strings use the low byte of each UTF-16 unit. Independently, `IOCTL_STORAGE_QUERY_PROPERTY/StorageDeviceIdProperty` ranks first ASCII, then nonzero binary 8/16-byte IDs, then the first remaining descriptor; association is not a selection filter. Layout comes from `IOCTL_DISK_GET_DRIVE_LAYOUT_EX`. NVMe enrichment first checks `StorageDeviceProperty.BusType`, then queries protocol-specific Identify Controller (CNS 1) and Namespace (CNS 0) separately. Each group returns `IdentifyOutcome::Ok`, `Failed`, `Empty`, or `NotAttempted { bus }`; one failed query cannot discard the other's identities. Windows serial is always retained. Namespace SubValue remains zero; multi-namespace association is unverified.

**Admin/timing/limits.** Admin required; physical queries use `GENERIC_READ`, except the ATA passthrough fallback described below. Elevated main-PC disk medians on 2026-10-04: supplied baseline 58 ms, final WP-A1 capture 27 ms (five samples per run; an earlier WP-A1 run measured 44 ms; no general speed claim). Physical enrichment now shares one 5 s caller-wait budget per disk; volume calls retain separate 5 s waits, and underlying synchronous IOCTLs can continue. Get-PhysicalDisk has 15 s. USB/RAID/bridge support varies; namespace descriptors depend on driver support. Existing unique-ID/layout unsupported codes 1/21/50/1112, plus unique-ID code 87, stay diagnostic-only. NVMe Identify failures, including unsupported requests, append `NVMe Identify Controller: Unavailable ({E})` / `NVMe Identify Namespace: Unavailable ({E})` only after an NVMe bus report; padded-empty controller serial appends `NVMe Identify Controller: Empty serial`. Non-NVMe skips and a failed bus probe stay diagnostic-only. Other failures follow the intact tree as `{Label}: {E}`; volume failures use `Drive {X}: Unavailable ({E})`, `Drive letters: {E}`, or `UniqueId (WMI): {E}`.

**Concurrency/timing (2026-10-04).** Four physical-disk jobs run at a time, each with `DISK_BUDGET = 5 s` from its own start, retaining the former single-request tolerance without accumulating it for every request. Native work overlaps the independent volume/WMI/SetupAPI snapshots. Within each disk, bus/protocol, full VPD and layout groups start independently; after an NVMe bus report, CNS 1, 0 and 3 start independently under the same deadline. CNS 0/CNS 3 association validation and rendering priorities remain unchanged. Failed groups cannot discard successful groups, and results render in the original WMI order. A caught per-disk panic leaves sibling jobs intact. A process-wide limit of 24 outstanding storage OS workers accommodates four NVMe disks with five requests each plus four volume slots; timed-out workers retain their slots, handles and buffers until returning, preventing unbounded accumulation across refreshes. ATA passthrough is additionally excluded per physical-disk index until its OS worker returns. The physical wait bound is approximately `min(ceil(disks / 4) × 5 s, 50 s)`, plus scheduling/parsing; it does not bound WMI, volume discovery or the entire section. Helper telemetry arrives in completion order. Elevated NVMe/SATA five-sample `--time` medians: initial 67 → 22 ms; paired repeats 71 → 39 ms and 58 → 41 ms. These warm, shared-PC measurements do not establish a general speedup; the shared budget also bounds failure tails independently of healthy-path gains. The 2040-byte disk body and every other existing full-dump section remained byte-identical, including CRLF, with only the concurrently added BATTERY section excluded. **Untested hardware/fallback paths:** real stuck/denied/malformed IOCTLs, more than four disks, saturation across refreshes, successful preferred ATA protocol, multi-namespace NVMe and USB/RAID/VMD/Storage Spaces. An owned-worker fixture verifies timeout retention and rejection of work after the deadline; it does not validate driver timeout behavior.

**Diagnostics/verification.** `.diag.txt` helper records include physical path, numeric reported BusType (or `unknown`), property, CNS/SubValue, returned buffer size (or `unknown` when no successful IOCTL reply is available), elapsed ms, and class (`ok`, `timeout`, `access-denied`, `unsupported`, `absent`, `malformed`, `ambiguous`, `placeholder`, `implausible`, `failed`). These telemetry records use the existing Error-shaped channel; their `class` determines whether a failure actually occurred. No serial bytes are included. Main-PC NVMe success and USB skip were exercised; deleting the sole added Adapter Serial line leaves a byte-identical baseline section. Adapter Serial is marked through the detail renderer's `id_value`; a temporary local check exercised that renderer and the shared masked text export with a fabricated serial, including the four-character minimum, whole-token boundaries and case-sensitive matching. **Untested hardware/fallback paths:** RAID/VMD, Storage Spaces, multi-namespace NVMe, Windows 10, Storage WMI/PowerShell failure, and NVMe access-denied/unsupported/timeout/malformed/empty replies.

**AD:** 01–06, 46, 74, 78–80, 98–104, 117–122.

**ATA source priority/order.** Reuse the validated `StorageDeviceProperty.BusType` from the NVMe gate; no extra bus query. Only `BusTypeAta` / `BusTypeSata` permit an ATA command. First query `StorageDeviceProtocolSpecificProperty` with `ProtocolTypeAta` / `AtaDataTypeIdentify` and a 512-byte payload request. On IOCTL, descriptor, payload-bound or integrity failure, retain its diagnostic and try `IOCTL_ATA_PASS_THROUGH` with the fixed read-only IDENTIFY DEVICE command `0xEC`. Only that fallback opens `GENERIC_READ | GENERIC_WRITE`; no DATA_OUT, DMA or other command is sent. Validate the returned header, data offset, exact 512-byte transferred length, returned-buffer bounds and completed task-file status (DRDY, no BSY/DF/DRQ/ERR). If Identify word 255 advertises signature `0xA5`, require the whole-block checksum to pass. Per-field string errors do not erase other fields. Empty strings stay absent; serial placeholders `UNKNOWN`, `UNKNOWN SERIAL`, `NONE`, `N/A`, `NA`, `NOT SPECIFIED`, `NOT AVAILABLE`, `DEFAULT STRING`, `TO BE FILLED BY O.E.M.`, all-zero digits, all-F strings and repeated-character serials are skipped with diagnostics. ATA serial/WWN values repeated on different disk rows are omitted without replacing Windows fields. ATA details appear after Windows Firmware, in serial/model/firmware/WWN order, before Adapter Serial and UniqueId details; Windows values are never replaced. Existing detail rendering marks only ATA serial and WWN with `id_value`, using the shared four-character minimum, whole-token, case-sensitive mask rules. Fabricated lines:

```text
    ├── ATA Serial (Identify): S6PUNF0R812345X
    ├── ATA Model (Identify): Samsung SSD 870 EVO 1TB
    ├── ATA Firmware (Identify): SVT02B6Q
    ├── ATA WWN: 5002538EA1B2C3D4
```

**ATA limits/verification.** Both sequential ATA sources share the disk's remaining 5 s caller-wait budget; passthrough also requests a 3 s driver timeout. A timed-out synchronous worker retains its handle/buffers and passthrough exclusion until the driver returns. Non-ATA/SATA buses are diagnostic-only skips; USB/SAT bridges and RAID/VMD vendor backends are excluded. An unknown/failed bus probe permits no ATA command. The protocol source's failure remains diagnostic-only when passthrough succeeds; failure/absent/unsupported/access-denied/timeout/malformed classes remain distinct. ATA parser fixtures are fabricated 512-byte blocks and cover string word order, partial string failures, serial placeholders, WWN support/validity/sentinels, optional integrity, descriptor bounds, task-file errors and short transfers. Elevated main-PC WP-B1 verification on 2026-10-04 exercised the SATA fallback: preferred protocol query returned unsupported code 1, passthrough returned 560 bytes in 77 ms, and serial/model/firmware matched the existing Windows fields. The three added lines are the only byte differences from WP-A1; removing them restores the complete DISK DRIVES report exactly, including its NVMe disk and CRLF. A separate elevated read-only Identify capture confirmed valid WWN support/active words but all-zero WWN words, so no WWN line is expected. WP-B1 disk median was 54 ms versus WP-A1's 27 ms, five full-machine samples each; single-run IOCTL latency and cross-run medians differ and imply no general speed claim. Captures remain in session temp. Masking was checked by tracing both new identity fields through the existing detail renderer's `id_value` and shared mask rules; no new CLI masked mode was added. **Untested ATA hardware/fallback paths:** successful preferred protocol query, a drive with nonzero WWN, legacy parallel ATA, Windows 10, and real access-denied/absent/timeout/task-file-error/malformed/integrity/placeholder replies. USB/SAT and RAID/VMD remain out of scope.

**Full storage descriptors.** The same bounded `StorageDeviceIdProperty` reply supplies the unchanged legacy-selected UniqueId and a separately validated descriptor list. The legacy selector's ranking, ASCII replacement, trailing-NUL trimming, association policy and early-stop behavior remain byte-identical. The full-list parser checks the known descriptor Version and bounds Size/count/payloads (at most 256 descriptors), requires a forward nonoverlapping NextOffset with at most seven zero alignment bytes for every nonterminal entry, rejects early termination/count mismatch, and permits a terminal zero offset or final aligned record length with at most seven bytes of zero padding/slack. An invalid list emits no added descriptor values; a legacy-selected value can still survive. Each retained descriptor carries CodeSet, SDK Type (`STORAGE_IDENTIFIER_TYPE`), Association and raw identifier bytes. Binary values use uppercase colon-separated bytes; ASCII/UTF-8 values retain case and interior spaces, trim trailing NUL padding, and reject invalid text/control characters. Unknown nonempty code sets produce an identifier-free diagnostic, while unknown type/association numbers remain explicitly labelled. SCSI association 0 (Windows Device) identifies a device/logical unit; 1 identifies a port; 2 identifies the target device. New detail lines use `id_value` through the existing renderer. Empty/zero, all-FF binary, repeated-character text, zero/all-F encoded identities and duplicates of any already displayed disk identity are suppressed with diagnostics. Added device/logical-unit EUI/NAA/MD5/SCSI-name identities repeated on different disks are omitted; shared port/target identities remain. Duplicate comparison preserves arbitrary serial case/punctuation and recognizes explicit hex encodings, including EUI/NGUID/GUID separator forms and `eui.` / `naa.` / `uuid.` strings; existing lines are never removed. Fabricated examples:

```text
    ├── Storage ID (port, vendor ID, ASCII): Samsung_Port_4A729C1E
    └── Storage ID (target device, NAA, binary): 50:02:53:8E:A7:49:3D:21
```

**Namespace descriptor source/limits.** Alongside the independent CNS 1 and CNS 0 requests, NVMe disks receive one `StorageDeviceProtocolSpecificProperty` / Identify CNS `0x03` request sharing the disk's 5 s budget, with each worker owning its independently opened handle for the same physical-device index. `ProtocolDataRequestSubValue` stays zero, using the driver's namespace selection for that handle; no hardcoded NSID 1 or namespace enumeration is introduced. The protocol payload must be exactly 4096 bytes. The list parser checks four-byte descriptor headers, reserved bytes, NIDT/NIDL, payload bounds, duplicate known types and zero-filled termination. EUI-64/NGUID/UUID/CSI lengths are exactly 8/16/16/1; unknown future types are bounded and skipped. All-zero and all-FF identity values are omitted with diagnostics; CSI is retained as command-set context and is not displayed as an identity. CNS 0 retains priority for EUI-64/NGUID; CNS 3 can backfill missing fields and add UUID, after duplicate suppression. Where both replies supply EUI-64 or NGUID, disagreement rejects CNS 3 enrichment rather than associating it with the wrong namespace. UUID uses protocol/RFC byte order, not Windows mixed-endian GUID conversion, and uses `id_value`. Failure/empty/skip diagnostics retain the shared timeout/access-denied/unsupported/absent/malformed classes and never contain identity bytes. Multi-namespace NVMe, USB/RAID/VMD bridges and populated UUIDs require separate hardware verification. Fabricated parser fixtures cover all four known types, future types, invalid lengths/reserved bytes/duplicates/truncation/termination and VPD count/offset inconsistencies; a fabricated renderer check verifies descriptor suppression, invalid-text isolation and masked UUID/ASCII/binary values under the existing minimum-four-character, whole-token, case-sensitive rules.

**WP-B2 hardware verification/timing (2026-10-04).** Elevated read-only captures covered both currently enumerated disks, NVMe and SATA; no USB disk was enumerated in this run. The active Standard NVM Express Controller uses `stornvme`; installed driver file version is `10.0.26100.8521`. CNS 3 with SubValue zero returned 4144 bytes, parsed successfully, and supplied the same EUI-64 as CNS 0; NGUID, UUID and CSI were absent. Retain the zero default on this driver; explicit NSID/multi-namespace behavior remains unverified. The NVMe VPD list contained one UTF-8 SCSI-name descriptor (CodeSet 3, Type 8, Association 0, 20 bytes), also the legacy-selected identifier. Its `eui.` identity repeats the already displayed EUI-64/selected UniqueId, so no extra descriptor line was printed. SATA rejected `StorageDeviceIdProperty` with unsupported code 50; existing ATA fallback and fields survived unchanged. The complete 2040-byte DISK DRIVES body matches the supplied WP-B1 body byte-for-byte, including tree connectors, order, values and CRLF. WP-B1 median was 54 ms; WP-B2 median was 72 ms, five samples each via `--time`; CNS 3 and the NVMe VPD query each measured 0 ms at whole-millisecond resolution in the after-dump telemetry. Cross-run medians do not isolate the new request's cost or imply a general performance result. Captures and the identifier-free elevated metadata probe are under session temp `opencode/wp-b2/`. **Untested hardware/fallback paths:** populated UUID/NGUID/CSI and multiple distinct VPD entries, port/target associations, CNS 0 failure with successful CNS 3 backfill, multi-namespace/explicit NSID, USB/RAID/VMD/Storage Spaces, Windows 10, and real CNS 3 access-denied/unsupported/absent/timeout/malformed/conflicting replies. Parser/renderer fixtures cover malformed and populated data; they do not establish those hardware paths.

## MOTHERBOARD

[Provider](src/hw/motherboard.rs), [firmware](src/win/firmware.rs).

```text
Manufacturer: ASUSTeK COMPUTER INC.
Product: PRIME Z690-P
Version: Rev 1.xx
SerialNumber: 221109684732518
Asset Tag: INV2024B7319
Location: Mainboard
Source: SMBIOS (direct)
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Manufacturer / Product | Board maker/model | No | Always in chosen path. |
| Version | Firmware board revision | No | Direct path, even empty. |
| SerialNumber | Board serial claim | Yes | Always in chosen path, even empty. |
| Asset Tag | Board asset string | Yes | Direct, nonempty. |
| Location | Board location string | No | Direct, nonempty. |
| Source | Literal `SMBIOS (direct)` | No | Direct path. |
| Model | WMI model | No | WMI path only, even empty. |
| SKU | WMI stock-keeping value | Yes | WMI path only, even empty. |

**Sources/order.** Shared `GetSystemFirmwareTable(RSMB, 0)`, type 2, offsets 4/5/6/7/8/0x0A → `root\cimv2:Win32_BaseBoard` if the final direct manufacturer is empty or firmware fails. Later records overwrite fields whose offsets exist. WMI prints Manufacturer, Product, Model, SKU, SerialNumber for each row, without separators. Direct reading avoids WMI while preserving its fallback inventory.

**Admin/timing/limits.** Admin app; firmware API itself needs no special privileged device handle. Historically sub-ms, shared initialization varies. Multiple boards collapse into one direct field set; expanded topology unverified. Empty WMI after a firmware error exposes the firmware error; otherwise an empty result can leave a blank body.

**AD:** 01–03, 09, 46. **Not built:** additional type-2 records/board-chassis handles — inventory topology; small decoding cost, presentation/primary-board compatibility work. PCIe Device Serial Number (DSN) — optional endpoint identity, not motherboard serial; supported PCI configuration access and possibly a narrow driver require research.

## CHASSIS

[Provider](src/hw/chassis.rs), [firmware](src/win/firmware.rs).

```text
Manufacturer: ASUSTeK COMPUTER INC.
Type: Desktop
Version: 1.2
Serial Number: CH2411B728493
Asset Tag: ENC2024K6198
SKU: DESK-Z690-ATX
Manufacturer (SMBIOS): Delta Electronics
Model/Part (SMBIOS): DPS-750AB-12
Revision (SMBIOS): A01
Serial (SMBIOS): PSU2418K73196
Asset Tag (SMBIOS): INV-PSU-2418
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Manufacturer | Enclosure maker | No | Required for any normal chassis fields. |
| Type | Type code with lock bit removed, decoded name or `Type {n}` | No | Type byte exists and manufacturer nonempty. |
| Version | Enclosure revision | No | Nonempty. |
| Serial Number / Asset Tag | Enclosure serial/asset claims | Yes | Nonempty. |
| SKU | Chassis SKU | Yes | SMBIOS ≥2.7, valid variable-length field, meaningful and different from existing chassis strings. |
| Power Supply #{n} (SMBIOS) | One-based rendered type-39 record number | No | At least two records have printable fields; precedes each rendered record. No header for one. |
| Manufacturer / Model/Part / Revision (SMBIOS) | PSU maker, OEM model/part and revision | No | Meaningful string in that type-39 record. |
| Serial / Asset Tag (SMBIOS) | PSU serial/asset claims | Yes | Meaningful string in that type-39 record; repeated-character values and values repeated on distinct printable PSU records are omitted with diagnostics; marked with `Out::id`. |

**Sources/order.** Shared RSMB snapshot: existing type-3 lines first, then printable type-39 records in table order, with Manufacturer, Model/Part, Revision, Serial and Asset Tag in that order; each field label ends in ` (SMBIOS)`. With at least two printable records, `Power Supply #{n} (SMBIOS)` precedes each, numbered from 1 among rendered records; a single record has no header. No WMI fallback or additional firmware read. Legacy fields use later present offsets. SKU is associated with the last type-3 record and follows its contained-element array; placeholders/control characters are rejected. Type-39 fields are decoded independently, outer-trimmed and filtered with the same optional SMBIOS placeholder rules. A record with no printable field emits no value text and one diagnostic. Printable PSU records still append when type-3 manufacturer is missing. No type 39 or only empty records leaves the existing section byte-identical.

**Admin/timing/limits.** Admin app; firmware read. Five-run median 0 → 0 ms on the dev machine (2026-10-04). Its type-39 record contains only placeholder strings and is omitted; meaningful PSU serial/asset fields remain untested on hardware. Missing chassis manufacturer gives `Chassis information not available.` A firmware failure adds `Error retrieving CHASSIS information: {E}`. In a printable record, a truncated/invalid type-39 field adds `{label}: Unavailable ({E})` and a diagnostic without dropping sibling fields; new errors contain no identifier values. Serial/asset values use the existing case-sensitive, whole-token masking with a four-character minimum. Multi-enclosure inventory is collapsed and unverified.

**AD:** 01–03, 09, 46, 73, 77, 124. **Not built:** separate extra enclosures/type-3 topology — exposes multi-chassis systems; decoding and stable group-order cost.

## (SM)BIOS

[Provider](src/hw/bios.rs), [firmware](src/win/firmware.rs), [WMI](src/win/wmi.rs).

**WQL projection (WP-A6).** Both production queries already select only needed properties; the live-capture helper now does too. Source priority, independent query failures, last-row behavior, and report text are unchanged.

**WP-A6 verification (2026-10-04).** Elevated section body byte-identical to the supplied baseline; five-run median 5 → 5 ms on this dev machine. Cross-OEM and failed-query paths were not exercised.

```text
Manufacturer: American Megatrends Inc.
Vendor: ASUSTeK COMPUTER INC.
Version: 2802
BIOS Version: 2802
Release Date: 09/27/2023
UUID: C736B9A2-154D-4E80-9A62-D8714F0B35C9
IdentifyingNumber: SYS24K731862
SerialNumber: BIOS24R862519
System Manufacturer: ASUSTeK COMPUTER INC.
System Product: PRIME Z690-P
System Serial: SYS24K731862
System SKU: ASUS-MB-Z690
System Family: Desktop
System Version: 1.2
OEM String (0x0038, 1): Asset Tag: INV24D8517
Component Name (SMBIOS): System Firmware
Component Version (SMBIOS): 2802
Component ID (SMBIOS): e542bf75-2169-4e86-91c5-7c18a95d0634
Component Release Date (SMBIOS): 2023-09-27T00:00:00Z
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Manufacturer / Version | BIOS vendor/version | No | Always, possibly empty. |
| Vendor | System-product vendor | No | Always, possibly empty. |
| BIOS Version | **WMI `SMBIOSBIOSVersion`, a BIOS version string**, not table major.minor | No | Always, possibly empty. |
| Release Date | Type-0 release-date string | No | Nonempty direct value. |
| UUID | System UUID | Yes | Always, possibly empty. |
| IdentifyingNumber | WMI system-product identity | Yes | Always, possibly empty. |
| SerialNumber | WMI BIOS serial | Yes | Always, possibly empty. |
| System Manufacturer / Product / Family | Firmware system strings | No | Nonempty direct values. |
| System Serial / System SKU | Firmware system serial/SKU | Yes | Nonempty direct values. |
| System Version | Type-1 revision | No | Meaningful optional value, excluding known placeholders. |
| OEM String (0xHHHH, n) | Explicitly labeled type-11 serial/asset/SKU/part number | Yes, value only | Accepted text; trimmed value after `:`/`=` is marked, not the full line. |
| Firmware Component #{n} (SMBIOS) | One-based rendered type-45 component number | No | At least two records have printable fields; precedes each rendered record. No header for one. |
| Component Name / Version / ID / Release Date (SMBIOS) | Type-45 firmware inventory strings, not machine identity | No | Each meaningful string independently; component ID is not treated as a per-unit serial. Association arrays are bounds-checked with diagnostics and never joined to devices; malformed associations leave these fields intact. |

**Sources/order.** Manufacturer/Version: type 0 → `Win32_BIOS.Manufacturer/Version` only when direct empty. Release Date: type 0 only. UUID: type 1 bytes → `Win32_ComputerSystemProduct.UUID` when direct empty. Vendor/IdentifyingNumber: `Win32_ComputerSystemProduct` only; BIOS Version/SerialNumber: `Win32_BIOS` only. Both WMI queries run independently with explicit selected properties in `root\cimv2`. Other System fields/version: type 1 only. OEM strings: type 11 only. Printable type-45 components then append after all existing lines, including WMI errors, in shared RSMB table order; each has Component Name, Version, ID and Release Date in that order, with ` (SMBIOS)` on each field label. Handles associate records internally and appear only in new diagnostics. At least two printable records get `Firmware Component #{n} (SMBIOS)` headers, numbered from 1; one gets only fields. Component strings are outer-trimmed and use the optional placeholder/control rules below; no extra OS query. A record with no printable field emits one diagnostic and no value text. Missing type 45 adds nothing. This retains WMI fields whose semantics have no proven direct equivalent.

**Admin/timing/limits.** Admin app; firmware plus WMI. Final five-run median 5 → 3 ms on the dev machine (2026-10-04). Its type-45 Name, Version and Release Date were present; Component ID had string index zero and was omitted. UUID swaps the first 4/2/2 bytes for every SMBIOS version, including zero/FF sentinels. Repeated direct records overwrite present fields; last WMI row wins. One failed WMI query blanks only its own fields, retaining direct/other-query fields, then adds `WMI query failed: {class}: {E}`. Type-45 fields survive either WMI query failure; a malformed/truncated inventory field adds `{label}: Unavailable ({E})` and a value-free diagnostic while sibling fields remain. OEM text must use an accepted explicit label, contain no controls and have a useful value not already in the legacy field sets; arbitrary OEM messages are omitted. Component ID, multi-component and cross-OEM hardware paths remain unverified; type-45 associations/state and BIOS characteristics are not decoded.

Accepted OEM labels (case-insensitive, trimmed): `serial`, `serial number`, `serialnumber`, `s/n`, `sn`, `asset tag`, `sku`, `part number`, `p/n`. Optional System Version/OEM values/chassis SKU reject controls, empty or only `0`/`F`/hyphens/spaces, and known placeholders: default string, to be filled by O.E.M./OEM, not specified/applicable/available, unspecified, unknown, none, n/a, system version/SKU/family/serial number, chassis serial number, no asset tag. This filtering does not rewrite legacy fields.

**AD:** 01–03, 09, 10, 46, 75, 76, 125. **Not built:** BIOS characteristics and type-45 associations/state — additional component context; typed decoding cost. Further WMI reduction — small latency gain; requires equality per field, never substitute table version for `SMBIOSBIOSVersion`.

## BOOT CONFIGURATION

[Provider](src/hw/boot.rs), [boot environment and UEFI variables](src/win/uefi.rs), [v1 GUID decode](src/hw/uuid.rs), [registry](src/win/registry.rs), [partition layout](src/win/storage.rs).

```text
Boot GUID: {1aa25000-7280-11ef-b2d7-00e04c681af3}
├── Type: Windows Boot Loader
├── Description: Windows 11
├── Embedded MAC: 00:E0:4C:68:1A:F3
├── On This PC: No
└── Created: 2024-09-14

BCD Object GUID: {c41b7a52-6e04-11f0-9d3a-806e6f6e6963}
├── Type: Firmware Application
├── Description: Windows Boot Manager
├── Node: no network card
└── Created: 2025-07-31

BCD Object GUID: {d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62}
├── Type: Windows Boot Loader
└── Description: Windows Recovery Environment

BCD Object GUID: {4b9e2f71-8c30-4a5d-b617-e3a90d2c5f48}
├── Type: Device options
└── Description: Windows Recovery

WinRE BCD: {d81e6a37-2b5c-4e91-a0f4-7c3b9e5d1a62} | In BCD: Yes

BootCurrent: Boot0003
BootOrder: Boot0003, Boot0001
Boot0003: Windows Boot Manager
├── ESP Partition: {5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}
└── Disk: Disk 0, partition 1
Boot0001: UEFI OS
├── ESP Partition: {5c9e1b74-3a28-4d6f-9b10-8e7c2a4f6d35}
└── Disk: Disk 0, partition 1
```

**Line shape.** Every line fits 96 characters. A combined `Label: value | Label: value` line that would be longer becomes a block: the first field as the parent line, then one child per remaining field (`├── `, the last `└── `) at column 0, same labels, values, order and marked ids. Shorter combined lines stay on one line. One blank line separates the groups: Boot GUID, each BCD object, WinRE, firmware entries.

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Boot GUID | `NtQuerySystemInformation(SystemBootEnvironmentInformation = 90)` BootIdentifier, lowercase braced; this is the `{current}` BCD loader object, so its `Type`/`Description` come from that object | Yes | Always first; `Unavailable ({reason})` on failure, `Unavailable (not present)` for an all-zero GUID. Type/Description only when the object exists in the loaded store. |
| BCD Object GUID | Generated object in `HKLM\BCD00000000\Objects`, lowercase braced, registry order | Yes | Every object except the Boot GUID object and the fixed well-known identifiers (bootmgr, fwbootmgr, memdiag, ntldr, current, default, globalsettings, bootloadersettings, resumeloadersettings, hypervisorsettings, dbgsettings, kernel debugger settings, emssettings, badmemory, ramdiskoptions, setup EFI/PCAT/boot entry, OS/resume target templates, VHD boot options, VMBFS boot instance). `Unavailable (not present)` when none remain. |
| Type | Object type code from `Description\Type`: Firmware/Windows Boot Manager, Windows Boot Loader, Resume from Hibernate, Windows Memory Tester, Windows Legacy OS Loader, Real-mode Boot Sector, Boot Application, Firmware Application, Device options; other codes `0xHHHHHHHH` | No | With each object line. |
| Description | Element `12000004` (`Elements\12000004\Element`) | No | Element present. |
| Embedded MAC | Node of a version-1 GUID (RFC 4122 variant), uppercase colon form; may be an adapter that is no longer installed | Yes | Version-1 GUID whose node is a unicast address. |
| On This PC | `Yes ({adapter description})` when the node equals a current (`Win32_NetworkAdapter.MACAddress`) or permanent (`GetIfTable2`, joined by interface GUID) address of a present adapter, else `No` | No | With Embedded MAC; `Unavailable ({reason})` when the adapter list fails. |
| Node | `no network card` for the `806E6F6E6963` marker, `random` for a multicast-bit node | No | Version-1 GUID without a usable MAC node. |
| Created | UTC date of the 60-bit version-1 timestamp (100 ns since 1582-10-15); generation time, often the install day, not proof of it | No | Every version-1 GUID. Non-v1 GUIDs get no suffix. |
| WinRE BCD | `WinreBCD/@id` in `System32\Recovery\ReAgent.xml` (UTF-8 or UTF-16), lowercase; a reference to the WinRE loader object, neutral in compare | Yes (masking) | File present; ` \| In BCD: Yes/No` against all store objects (`Unknown` when the store is unreadable). `Not present` when the file is absent (WinRE not configured); `Unavailable (not set)`. |
| BootCurrent / BootOrder | EFI global variables (`{8BE4DF61-93CA-11D2-AA0D-00E098032B8C}`) as `Boot####` names | No | UEFI boot with readable variables. Not identifiers: the same numbers occur on many machines. |
| Boot#### | `EFI_LOAD_OPTION` description for each BootOrder entry plus BootCurrent when it is not in the order | No | Per entry; `Unavailable ({reason})` when missing or malformed. Not an identifier. |
| ESP Partition | Unique partition GUID from the first Hard Drive media node (type 4, subtype 1, GPT signature type 2), lowercase braced; the same GUID is a `Partition GUID` in DISK DRIVES, so it is neutral in compare | Yes (masking) | Entry has a GPT hard-drive node; network/USB vendor paths show only the description. |
| Disk | `Disk {n}, partition {m}` from `IOCTL_DISK_GET_DRIVE_LAYOUT_EX` over `Win32_DiskDrive.Index` disks, or `Not found` | No | With ESP Partition. |
| Firmware boot entries | `Unavailable (legacy BIOS boot)` from `GetFirmwareType`, or `Unavailable ({reason})` when the boot variables cannot be read | No | Replaces BootCurrent/BootOrder/Boot#### lines. |

**Sources/order.** Boot GUID, generated BCD objects, WinRE, then firmware entries. The process enables `SeSystemEnvironmentPrivilege` once (not restored) before the first `GetFirmwareEnvironmentVariableExW`; nothing is written to BCD, firmware variables, registry or disks. Reasons map Win32 codes: access denied (5, 1300, 1314), not present (2, 3, 203, 1168), unsupported (1, 50, 120), malformed (parser), else `error 0xHHHHHHHH`.

**Admin/timing/limits.** Admin required: `HKLM\BCD00000000` and firmware variables are denied otherwise. Verified elevated on the main PC (2026-12-06): Boot GUID equals `bcdedit /enum {current}`, the object list equals `bcdedit /enum all` minus well-known ids, and the ESP partition GUID matches a DISK DRIVES Partition GUID. Legacy BIOS, non-admin and non-v1 loader paths with an embedded MAC were not exercised on hardware (this PC's loader GUID is random; its firmware-application objects carry the no-network-card node).

**Not built:** offline BCD stores on the ESP, Boot#### probing beyond BootOrder/BootCurrent, optional-data GUIDs inside load options (untyped), and `reagentc` cross-checks.

## SYSTEM INFORMATION

[Provider](src/hw/system.rs), [registry](src/win/registry.rs), [firmware](src/win/firmware.rs), [time](src/win/time.rs), [anti-cheat detector](src/win/anticheat.rs), [LSA, SID and host name](src/win/security.rs), [IP Helper](src/win/iphlp.rs).

**WQL projection (WP-A6).** The licensing fallback selects only `OA3xOriginalProductKey`; all rows remain in provider order, including null/empty keys. MSDM priority, Product ID fallback, identifier marking, and per-item error text are unchanged.

**WP-A6 verification (2026-10-04).** Elevated section body byte-identical to the supplied baseline; licensing WMI fallback exercised with MSDM absent. Five-run median 85 → 8 ms on this dev machine. Multiple-row licensing and access-denied/malformed fallback paths were not exercised.

```text
OEM Key in Firmware: Yes
Windows Product Key: 9QH4V-2WJ7R-K6D8M-P3X5Y-TNFBC
Product ID: 00330-80000-00000-AB719
Machine GUID: b27f41e8-902c-4e63-a185-7d36c04982ba
Hardware Profile GUID: {71A25E94-D6B8-4C02-9F31-826C50A7B493}
Install Date: 2024-03-19 14:27:36
Computer Name: DESKTOP-7Q3M2KD
Machine SID: S-1-5-21-2844193570-1457083921-3920175548
Profile SID: S-1-5-21-2844193570-1457083921-3920175548-1001
├── Path: C:\Users\Alex
└── Matches Machine SID: Yes
Profile SID: S-1-5-21-1093847562-3381920475-2210984736-1001
├── Path: C:\Users\Alex.OLD
└── Matches Machine SID: No
SQM Machine ID: {6F1E2D3C-8A4B-4C7D-9E21-5B3A7C9D0E14} | Copies: 1 of 1 match
Windows Update Client ID: 8c2e4b1a-73d5-4f09-b6a2-1e9c5d7f3a28
DHCPv6 DUID: 00-01-00-01-2E-8B-41-5C-00-E0-4C-68-1A-F3
├── Embedded MAC: 00:E0:4C:68:1A:F3
├── On This PC: No
└── Created: 2024-09-28
Anti-cheat: No supported anti-cheat detected (snapshot only)
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Windows Product Key | Firmware OA3 key | Yes | Nonempty key from chosen source. |
| OEM Key in Firmware | `Yes` for a nonempty OA3 key, `No` for an empty/null key; not Windows activation status | No | Each successful firmware-key lookup result; unresolved lookup errors stay unavailable rather than claiming No. |
| Product ID | Windows licence ProductId / OS SerialNumber, not a hardware serial | Yes | Successful nonempty source. |
| Machine GUID | Windows installation GUID | Yes | Registry value nonempty; not firmware UUID. |
| Hardware Profile GUID | Profile **0001** GUID | Yes | Registry value nonempty; not necessarily current profile. |
| Install Date | Signed Unix seconds converted to local time | No | Successful type read and time conversion. |
| Computer Name | `GetComputerNameExW(ComputerNamePhysicalDnsHostname)` | Yes | Always (or `Unavailable (E)`). |
| Machine SID | Local account domain SID from `LsaQueryInformationPolicy(PolicyAccountDomainInformation)`; created at install or sysprep | Yes | Always (or `Unavailable (E)`). |
| Profile SID | One line per ProfileList key starting `S-1-5-21-` or `S-1-12-1-` (key name as stored, `.bak` keys included) with `Path` (`ProfileImagePath`, expanded) and `Matches Machine SID` | SID Yes; Path Yes when read (marked only so Mask IDs hides the user name; compare keeps `Path` a neutral label); match No | `Yes` = machine SID plus one RID; `No (Microsoft Entra account)` for `S-1-12-1-`; `No (domain account)` when `LookupAccountSidW` resolves it to a domain other than the local account domain; otherwise `No` (a profile left from an older machine SID). |
| SQM Machine ID | HKLM `SOFTWARE\Microsoft\SQMClient\MachineId`, as stored. `Copies: n of m match` counts nonempty `deviceId` values found under HKLM `SOFTWARE\Microsoft\Windows\CurrentVersion\OneSettings` (walked to depth 3, at most 512 keys; seen live in `appcompat\runtimesdbincloud\QueryParameters`; the WSD keys named in research held no copy) and how many equal it case-insensitively | ID Yes; Copies No | Value nonempty; Copies part only when at least one copy exists. |
| Windows Update Client ID | HKLM `SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\SusClientId` | Yes | Value nonempty. |
| DHCPv6 DUID | HKLM `SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Dhcpv6DUID` (REG_BINARY) as uppercase `-` hex. Type 1 (LLT) and 3 (LL) with hardware type 1 and a 6-byte address add `Embedded MAC` and `On This PC`: `Yes ({adapter description})` when a `GetIfTable2` row (non-filter rows first) has it as current or permanent address, else `No`. LLT adds `Created` (UTC date, seconds since 2000-01-01). The DUID can keep the MAC of an older network card | DUID and Embedded MAC Yes | Value present; `Unavailable (not present)` when IPv6 never wrote one. |
| Any new label with `Not present` | Registry key/value absent (codes 2/3), a normal state that does not color the section as a warning; other failures use `Unavailable (E)` | No | Item missing. |
| Any item label with `Unavailable (E)` | Unresolved item error | No | All its sources fail. |
| Anti-cheat | `No supported anti-cheat detected (snapshot only)`, `Running or detected ({names})`, or `Status unavailable` | No | Always appended after existing system fields/errors; names come from the embedded database. |
| Hardware check guidance | Exact guidance below | No | Detected or unknown snapshot. |
| Anti-cheat evidence | `{display name} ({category})`, then one child `├── {layer}: {recognized name}` per evidence hit (last `└──`) | No | One block per detected AC; category is `kernel anti-cheat` (MUST_GATE), `intrusive` (SHOULD_GATE), or `lightweight` (DONT_GATE); evidence layers are `service`, `loaded driver`, or `process`. |

**Sources/order.** Key: `GetSystemFirmwareTable(ACPI, MSDM)` with length/type/checksum validation → `root\cimv2:SoftwareLicensingService.OA3xOriginalProductKey`. Product ID: HKLM `SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProductId` → `Win32_OperatingSystem.SerialNumber`. Machine GUID: HKLM `SOFTWARE\Microsoft\Cryptography\MachineGuid`. Hardware Profile GUID: HKLM `SYSTEM\CurrentControlSet\Control\IDConfigDB\Hardware Profiles\0001\HwProfileGuid`. Install Date: CurrentVersion `InstallDate`, DWORD → QWORD → signed integer string. Registry reads use the 64-bit HKLM view. Firmware/registry first avoids slow WMI without confusing hardware and OS identities. The install identifiers (Computer Name through DHCPv6 DUID) follow Install Date and precede the anti-cheat lines; each is independent, so one failure leaves the others intact. `LookupAccountSidW` runs only for `S-1-5-21-` profiles that do not match the machine SID, all on one detached worker with a 2 s total budget. Lookups not finished by then (for example a domain-joined PC with no reachable domain controller) show `Matches Machine SID: No` and add a `LookupAccountSidW` diagnostic (code 1460); the late worker cannot change the report.

**Anti-cheat guidance (WP-0B).** All hardware sections retain their order and existing fields; no new section, setting or collection refusal is added. The coordinator caches one `win::anticheat::detect()` result per collection in `Ctx`; direct SYSTEM INFORMATION collection initializes the same cache on demand. Refresh/Old View start a fresh collection. Existing section view, Copy, Old View and TXT export receive the appended text through the ordinary report path. Guidance and recognized names are context, never `Section.ids`, and the existing system `Source` string is preserved.

Detected snapshots append the section-4 summary and warning, followed by each AC's category and all recognized evidence. Example with fabricated matched records:

```text
Anti-cheat: Running or detected (Riot Vanguard)
Hardware check may be less reliable while anti-cheat is active.
Some hardware tools refuse to run.
Anti-cheat evidence: Riot Vanguard (kernel anti-cheat)
├── service: vgc
└── loaded driver: vgk.sys
```

Unknown snapshots append exactly:

```text
Anti-cheat: Status unavailable
Hardware check may be less reliable.
Optional driver reads are disabled because anti-cheat status could not be verified.
```

The snapshot uses read-only SCM service state, loaded-driver basenames and a Toolhelp process-basename snapshot against the embedded 34-entry version-1 detection database. Installed/stopped services or files on disk alone do not establish presence. All layers must complete for the no-AC line; a detected match takes presence precedence over another layer's failure, which remains in diagnostics. MUST_GATE/SHOULD_GATE/DONT_GATE are rendered as guidance only in WP-0B; no current user-mode collector is blocked. Associated sample titles are not asserted to be running. No arbitrary paths, command lines, PIDs or addresses are reported.

**Detection limits and diagnostics.** The engine bounds caller wait to two seconds, growth attempts to three, services to 8,192, modules to 4,096 and processes to 65,536. At most one unfinished detection worker exists per process; busy/timeout/panic, denied/partial/malformed/null-module or database failures remain unknown. A late worker cannot rewrite the cached result. SYSTEM INFORMATION records failed layers through `Out::fallback_failed`; helper diagnostics also retain errors when this section is filtered out. Diagnostics preserve the actual API operation/code and use a fixed layer-unavailable description, never arbitrary enumeration strings. Snapshots and database aliases are version-dependent observations, not complete absence guarantees.

**WP-0B verification (2026-10-07).** Elevated full and filtered dumps on Windows 11 25H2 build 26200.8655 reported a clear v1 snapshot; removing only the added no-AC line restored the full baseline bytes, including every section body, CRLF, padding and separators. The existing elevated detector check passed three scans with privilege restoration and no handle accumulation. Inline fabricated checks cover clear/unknown/unsupported-version, all gate categories and evidence layers, a detected match plus a failed layer, cached unknown, safe diagnostics, unchanged IDs/source, masked guidance and full-report byte restoration. No active AC/version was available for validation; those cases are fixture-only. Actual GUI section/Copy/Old View/TXT export, repeated Refresh and real denied/timeout paths still require owner-machine verification. Timing is recorded in Global behavior above.

**Admin/timing/limits.** Admin app; registry ACLs still apply. Historically tens of ms with licensing fallback; current timing unverified. No installed-key decoder or actual license-state query. `OEM Key in Firmware` reuses the existing MSDM/OA3 lookup, adding no activation query or latency. Missing MSDM is normal on many PCs; WMI can supply multiple rows/keys. Empty GUIDs are omitted, not replaced. Per-item errors preserve other lines.

**AD:** 01–03, 46. **Not built:** UEFI variables beyond the boot entries BOOT CONFIGURATION reads and the TPM copies TPM MODULES reads. No arbitrary variable scraping.

## RAM MODULES

[Provider](src/hw/ram.rs), [firmware](src/win/firmware.rs).

**WQL projection (WP-A6).** The incomplete-SMBIOS fallback selects only `DeviceLocator`, `Manufacturer`, `PartNumber`, `Capacity`, and `SerialNumber`. Inventory/order, unique-match overlays, null-capacity handling, UTF-16 table widths, and serial marking are unchanged.

**WP-A6 verification (2026-10-04).** Elevated section body byte-identical to the supplied baseline; five-run median 0 → 0 ms on this dev machine. Complete SMBIOS won, so the narrowed WMI fallback remains untested on real hardware.

```text
DeviceLocator   Manufacturer PartNumber     Capacity SerialNumber
-----------------------------------------------------------------
DIMM_A2         Kingston     KF432C16BB1/16 16 GB    8C31D7A2
DIMM_B2         Kingston     KF432C16BB1/16 16 GB    8C31D7B9
```

The example illustrates columns; actual padding is calculated from the rows (minimum widths 15/12/10/8/12 UTF-16 units), including padding after the last column.

| Column | Meaning | ID | Appears when |
|---|---|---|---|
| DeviceLocator | Firmware/WMI slot label | No | Each selected module row. |
| Manufacturer | Module maker string | No | Each row; empty possible on fallback. |
| PartNumber | Module part/model string | No | Each row. |
| Capacity | Bytes / 2^30 rounded ties-to-even to whole `GB` (legacy label) | No | Each row; unknown/null fallback can be `0 GB`. |
| SerialNumber | Module serial claim | Yes when nonempty | Each row; empty string unmarked. |

**Sources/order.** Shared type 17 (locator 0x10, maker 0x17, part 0x1A, serial 0x18, size 0x0C/extended 0x1C) if every field of every selected record is complete → `root\cimv2:Win32_PhysicalMemory`. On incomplete firmware, WMI owns inventory/order; direct fields overlay only a unique exact locator or serial match with no conflicting locator or reused match. No position-based join. Empty type-17 slots (size zero) are skipped; unknown/extended/KB sizes are decoded before formatting. Direct source removes WMI when equivalent.

**Admin/timing/limits.** Admin app; firmware read. Current direct timing unverified; old WMI ~2 ms. These are firmware-published fields, not SPD EEPROM reads. No rows gives `No RAM modules detected.` WMI conversion failures become collector errors. Unusual/ambiguous DIMM layouts rely on WMI; cross-platform coverage unverified.

**Optional SPD block (WP-1C).** With ON, prepared dependencies and a clear gate, append `SPD (driver-read, PawnIO)` and separate `SPD Module #n (driver-read, PawnIO)` records. `SPD Controller/Address (PawnIO)` describes i801/address context and explicitly says the SMBIOS association is unproven. It is never joined to `DeviceLocator` by order/address/serial equality. `SPD Manufacturer (driver-read, PawnIO)` (JEP106 name/bank/code), `SPD Part Number (driver-read, PawnIO)` and `SPD Memory Type (driver-read, PawnIO)` are unmarked context. `SPD Serial (driver-read, PawnIO)` is an uppercase eight-digit manufacturing claim, marked with `Out::id`; zero/all-ones is omitted with a value-free diagnostic. Duplicate serials keep their separate addresses and record nonuniqueness. The firmware serial is never replaced. The TXT comparison parser separates SPD from table rows; lacking a proven stable slot mapping, differing SPD serials remain unpaired source records. Optional-source presence does not change a firmware identifier.

**Decode and failure bounds.** DDR4 revision 1.x uses manufacturer bytes 320–321, serial 325–328 and 20-byte part number 329–348; DDR5 revision 1.x uses manufacturer 512–513, serial 517–520 and 30-byte part number 521–550. Validate declarations/full buffer length, DDR4 CRC regions 0–125 and 128–253, and DDR5 CRC 0–509. Manufacturing fields are outside these CRC regions; CRC validity does not authenticate them. No automatic endian guess: byte reads retain SPD order, and explicitly word-swapped captures normalize adjacent bytes before decoding. Bad required CRC/layout rejects the slot; malformed manufacturer/part fields retain independent valid fields with diagnostics. Bus/arbitration/read/timeout/cleanup failures stop that controller and retain completed slots; unsupported hubs or malformed slots have diagnostics. Page pointers are restored on success and failure. A failed SMBIOS/WMI table attempt still permits independent SPD output.

**Verification limits.** Fabricated DDR4/DDR5 buffers and a byte-protocol fake cover page restoration (including initially selected DDR4 page 1), word swapping, length/type/revision/CRC rejection, sentinel/invalid fields, partial slots, duplicate serials, fresh gate refusal, OFF, missing-source/error messages, masking and TXT comparison. A unit test checks both embedded artifacts against their SHA-256 pins. No live PawnIO setup, device, module, driver or bus operation was performed. Controller/DDR4/DDR5 bring-up, real field comparison, latency/hit rate, concurrent-monitor behavior and cancellation/cleanup need an owner-authorized AC-free lab. Exact pins and sources: [PawnIO client notes](../kernel/pawnio/README.md).

**AD:** 01–03, 45, 46; the optional source-labeled SPD block is the intentional addition in this task. **Not built:** bank locator, asset tag, configured/rated speed — useful slot/profile context already in type 17; small decoding/presentation cost. Other controllers, SPD profiles/date fields and the broader service lifecycle remain outside this client-only task.

## CPU

[Provider](src/hw/cpu.rs), [firmware](src/win/firmware.rs), [registry](src/win/registry.rs).

```text
Name: 12th Gen Intel(R) Core(TM) i7-12700K
ProcessorId: BFEBFBFF00090672
SerialNumber: CPU24J731982

CPUID Vendor: GenuineIntel
CPUID Signature (decoded): Family 6, Model 151, Stepping 2
Socket Designation (SMBIOS): CPU1
Socket Manufacturer (SMBIOS): Intel(R) Corporation
Socket Part Number (SMBIOS): BX8071512700K
Socket Asset Tag (SMBIOS): CPU-INV-2418
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Name | Processor name from registry/WMI | No | Direct processor or each WMI row. |
| ProcessorId | CPUID signature and feature flags reported by firmware/WMI, shared by CPUs of the same model | No | Each processor row. |
| SerialNumber | Firmware/WMI serial or OEM placeholder | Yes when nonempty | Direct path; WMI only when property is non-null (empty still shown). |
| CPUID Vendor | Leaf-0 vendor bytes (EBX, EDX, ECX) | No | Always, after blank line. |
| CPUID Signature (decoded) | Leaf-1 Family/Model/Stepping | No | Maximum leaf permits leaf 1. |
| CPUID Serial Number | Leaf-3 EDX:ECX as 16 hex digits | Yes | Maximum leaf ≥3, CPUID.1:EDX bit 18 (PSN) set, and result nonzero; unsupported PSN is diagnostic-only. |
| CPU Socket #{n} (SMBIOS) | One-based rendered type-4 socket number, not an OS processor index | No | At least two records have printable fields; precedes each rendered record. No header for one. |
| Socket Designation / Manufacturer (SMBIOS) | Per-socket firmware context | No | Meaningful independently decoded string. |
| Socket Part Number (SMBIOS) | CPU model/part context | No | Meaningful string and SMBIOS ≥2.3. |
| Socket Asset Tag (SMBIOS) | Per-socket asset claim | Yes | Meaningful string and SMBIOS ≥2.3; repeated-character values and values repeated on distinct printable socket records are omitted with diagnostics; marked with `Out::id`. |

**Sources/order.** Direct path requires exactly one populated, enabled type-4 CPU of processor type 3, nonzero/non-FF ID and nonempty serial. Name comes from HKLM `HARDWARE\DESCRIPTION\System\CentralProcessor\{n}\ProcessorNameString`; all numeric logical-processor subkeys must have the same nonempty name. Otherwise use `root\cimv2:Win32_Processor` preserving row order. ProcessorId is the little-endian type-4 qword as uppercase X16; live CPUID EDX:EAX must not replace it. CPUID leaves 0/1/3 are independent and still print if WMI fails. Per-socket metadata appends from the same RSMB snapshot after CPUID and any legacy WMI failure line, with Socket Designation, Manufacturer, Part Number and Asset Tag in that order; each field label ends in ` (SMBIOS)`. Handles associate records internally and appear only in new diagnostics. At least two printable records get `CPU Socket #{n} (SMBIOS)` headers in table order, numbered from 1; one gets only fields. Unpopulated/disabled sockets can supply firmware context without association to WMI rows or registry indices. Optional values are outer-trimmed and use the BIOS placeholder/control rules. A record with no printable field emits one diagnostic and no value text. No type 4 adds nothing; older SMBIOS versions omit unsupported asset/part offsets.

**Admin/timing/limits.** Admin app; registry/firmware/CPUID user-mode sources. Five-run median 0 → 0 ms on the dev machine (2026-10-04), previously ~1 s WMI. Single-socket legacy lines stay byte-identical; its Designation/Manufacturer append, while placeholder Part Number/Asset Tag values are omitted. Multi-socket, disabled/unclear states and missing serial force WMI for legacy fields; successful multi-socket behavior and meaningful socket asset/part hardware fields are unverified. Metadata still survives WMI failure; each malformed/truncated field adds `{label}: Unavailable ({E})` and a value-free diagnostic without removing siblings. Asset tags use case-sensitive, whole-token masking with a four-character minimum. Leaf 3 is only displayed with the PSN feature bit set. Legacy OEM placeholder serials remain visible and remain marked as IDs for masking.

**AD:** 01–03, 45, 46 (partial-output conventions), 126. **Not built:** type-4-to-WMI multi-socket association — OS/socket matching needs platform evidence. PPIN — platform-specific inventory number; privileged MSR interface/firmware locks and driver cost, untested.

## TPM MODULES

[Provider](src/hw/tpm.rs), [TPM helper](src/win/tpm.rs), [firmware](src/win/firmware.rs), [TBS](src/win/tbs.rs).

**WQL projection (WP-A6).** `Win32_Tpm` selects `ManufacturerIdTxt`, `ManufacturerId`, `ManufacturerVersion`, `SpecVersion`, `IsEnabled_InitialValue`, and `IsActivated_InitialValue`. The WMI wrapper retains `__PATH`/`__RELPATH` for both method calls; first-object behavior, initial-state fallbacks, nonzero method errors, independent EK collection, and identifier marking are unchanged.

**WP-A6 verification (2026-10-04).** Elevated section body byte-identical to the supplied baseline; WMI status and native EK sources retained with no method/object-path diagnostics. Five-run median 279 → 310 ms on this dev machine; no TPM speed gain established. Absent/disabled TPM, initial-state and PowerShell fallbacks, nonzero method codes, TPM 1.2, and a second TPM implementation were not exercised.

```text
TPM: ENABLED
TPM Manufacturer: IFX
TPM Version: 7.85.4555.0
TPM Spec Version: 2.0, 0, 1.59
Sha256 Hash: 73a19d6c8f204be592d37a06c4185f9b2e641c7a908d53f68b12e074a9c635d2
Serial Number: 03A761B29E845C17D0F638
Thumbprint: 49B617C230A8E56D91F47B0C3D825AE679104FC2
Issuer: CN=IFX TPM EK CA, O=Infineon Technologies AG
TPM Vendor (SMBIOS): IFX
TPM Spec Version (SMBIOS): 2.0
TPM Firmware Version (SMBIOS): 0x00070055 0x11CB0000
TPM Characteristics (SMBIOS): Configurable via OEM proprietary mechanism
TPM Description (SMBIOS): Firmware TPM
TPM Spec Version (TBS): 2.0
Windows AIK Hash: 5B07E2C94A18D63F0E7A21C8B954D6F31A0C87E2D45B9F16C3E8A70B2D61F49C
EK Copy Sha256 (NVRAM): 73A19D6C8F204BE592D37A06C4185F9B2E641C7A908D53F68B12E074A9C635D2
└── Matches Current EK: Yes
Random Seed Sha256 (NVRAM): Not present
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| TPM | `ENABLED`, `DISABLED`, or `UNKNOWN (IsEnabled failed: 0xHHHHHHHH)` | No | Present status; unknown for nonzero TPM method return. |
| TPM Manufacturer | ManufacturerIdTxt or numeric `0x` + 8 hex digits | No | Nonempty WMI value. |
| TPM Version / TPM Spec Version | Manufacturer firmware/spec strings | No | Nonempty WMI values; PowerShell status fallback omits them. |
| Sha256 Hash | SHA-256 of default EK public-key encoding (native lowercase hex) | Yes | Enabled and usable EK output. |
| Serial Number | EK certificate serial, **not chip serial** | Yes | Usable certificate field. |
| Thumbprint | EK certificate SHA-1 thumbprint | Yes | Usable certificate field. |
| Issuer | Literal CN/O components, in that order | No | At least one usable component. |
| TPM Firmware #{n} (SMBIOS) | One-based rendered type-43 record number | No | At least two records have printable fields; precedes each rendered record. No header for one. |
| TPM Vendor / Spec Version (SMBIOS) | Four-byte ASCII vendor ID and major.minor specification version | No | Valid independently decoded field; specification version must be 1.2 or 2.0. |
| TPM Firmware Version (SMBIOS) | Raw words as `0x{v1:08X} 0x{v2:08X}` | No | Both complete DWORDs in one line; a failed word becomes `Unavailable ({E})` in its position without dropping the other. No vendor-specific version interpretation. |
| TPM Characteristics (SMBIOS) | DMTF 7.44 bit names, comma-separated | No | Complete field: bit 2 `Not supported`, 3 `Configurable via firmware update`, 4 `Configurable via platform software`, 5 `Configurable via OEM proprietary mechanism`; other set bits combined as `0x` + 16 uppercase hex digits. Zero → `None reported`. Context, not unit identity. |
| TPM Description (SMBIOS) | Optional firmware-published description | No | Meaningful valid string. |
| TPM Spec Version (TBS) | TPM 1.2/2.0 from `Tbsi_GetDeviceInfo` | No | Always appended: version, `Not found`, or `Unavailable ({E})`. |
| TPM Version Cross-check | Plain observation about SMBIOS/TBS disagreement | No | Within each rendered record when specification versions differ (`SMBIOS {major}.{minor} differs from TBS {major}.{minor}`) or TBS finds no TPM (`SMBIOS reports a TPM; TBS did not find one`). Never changes status or records a mismatch as an error. |
| Windows AIK Hash | `HKLM\SYSTEM\CurrentControlSet\Services\TPM\WMI` `WindowsAIKHash`, uppercase hex for REG_BINARY, text as stored otherwise | Yes (masking; neutral in compare) | Always appended after the firmware lines; `Unavailable ({reason})` when absent or unreadable. |
| EK Copy Sha256 (NVRAM) | SHA-256 of the UEFI variable `OfflineUniqueIDEKPub` (vendor `{EAEC226F-C9A3-477A-A826-DDC716CDC0E3}`), uppercase hex. The variable is the raw EK RSA modulus (256/384/512 bytes); it is hashed as PKCS#1 DER with exponent 65537, the same basis as `Sha256 Hash`. Other lengths hash the raw bytes | Yes | Always appended; a `└── Matches Current EK: Yes/No` child line (the combined line exceeds 96 characters) (case-insensitive compare with `Sha256 Hash`) only when the section shows an EK hash; `Not present` when the variable is absent; `Unavailable ({reason})` on access or firmware failure. |
| Random Seed Sha256 (NVRAM) | SHA-256 of the raw `OfflineUniqueIDRandomSeed` variable, uppercase hex | Yes | Always appended; `Not present` / `Unavailable ({reason})` as above. `UnlockIDCopy` is never read. |

**Sources/order.** Status: first `Win32_Tpm` in `root\cimv2\Security\MicrosoftTpm` → PowerShell `Get-Tpm`. `IsEnabled`/`IsActivated` methods are read; only enabled controls the visible status. Missing/unsupported Boolean output can use the corresponding initial-state property; a returned nonzero TPM method code remains unknown. EK, only when enabled: Microsoft Platform Crypto Provider (`NCryptOpenStorageProvider`, `PCP_EKPUB`, `PCP_EKNVCERT`, `PCP_EKCERT`) plus crypt32 → full `Get-TpmEndorsementKeyInfo -Hash 'Sha256' | Format-List` fallback. Native path accepts RSA public blobs, hashes PKCS#1 DER, requires exactly one manufacturer certificate and at most one identical additional certificate, and rejects long/multiline issuer formatting. This preserves legacy encodings and ambiguous certificate behavior rather than inventing a different native result.

Firmware context independently appends in shared RSMB type-43 table order: Vendor, Spec Version, the paired raw Firmware Version words, decoded Characteristics, Description, then an optional cross-check observation. At least two printable records get `TPM Firmware #{n} (SMBIOS)` headers, numbered from 1; one gets only fields. Handles associate records internally and appear only in new diagnostics. A record with no successfully decoded numeric field or meaningful string emits one diagnostic and no value text. TBS version appends last. The TBS query runs even when no firmware record exists or legacy status collection fails, and a TBS failure cannot discard firmware/status/EK fields. Description uses the optional SMBIOS placeholder/control rules; vendor bytes allow only printable ASCII with trailing NUL padding. No new identity value is introduced by this context. TBS comes from runtime-loaded System32 `tbs.dll`; no context, command submission or key use. Only specification versions are compared; Microsoft reserves the device-info interface/revision fields, so they are not interpreted or compared to firmware versions.

**Admin/timing/limits.** Admin app; TPM/EK policies can deny access. Final five-run median 279 → 286 ms on the dev machine (2026-10-04); one type-43 record and TBS both reported specification 2.0. The final parallel dump took 825 ms for this section; timing medians use sequential per-provider runs. PowerShell processes each have 15 s; provider still 60 s. TBS has a two-second caller bound; an outstanding native call owns its DLL until it returns. Not-found is distinct from missing DLL/API, access denial, timeout and unsupported/malformed version results; failures retain their codes and value-free diagnostics. A malformed/truncated firmware field adds `{label}: Unavailable ({E})` without losing siblings. TPM 1.2, mismatches, no-record/not-found, missing API, access-denied and timeout paths remain unverified on hardware. Native EK parity was tested on one Intel TPM; second TPM implementation gate is unmet. ECC/ambiguous stores use fallback; their live parity is unverified. Fallback parser retains only the next nonempty certificate-field line; repeated keys overwrite. No key possession, certificate binding/chain or attestation verification. Absent status gives `TPM OFF`; unknown/empty collection uses `Unable to retrieve TPM information`, optionally `: {E}`. EK failures can give `Unable to retrieve detailed TPM information`, optionally `: {E}`.

**AD:** 01–03, 11, 46, 127. **Not built:** TBS command-based capability/firmware cross-check — command/state semantics and TPM1.2 compatibility cost. ECC/complete multi-certificate native EK and certificate validation — broader coverage/authenticity evidence; encoding/order and second-TPM testing cost.

## USB DEVICES

[Provider](src/hw/usb.rs), [SetupAPI](src/win/setupapi.rs), [hub helper](src/win/usbhub.rs).

```text
Device: SanDisk Ultra USB Device
Serial: 4C530001281019105732
Serial (device): 4C530001281019105748
Device Manufacturer: SanDisk
Device Product: Ultra
Hardware ID: USB\VID_0781&PID_5581&REV_0100
Container ID: {B9E25D41-73AF-4CA8-9F26-2D805671A493}
----------------------------------------
Device: USB Receiver
Serial (device): 83917A5E
Device Manufacturer: Logitech
Device Product: USB Receiver
Hardware ID: USB\VID_046D&PID_C52B&REV_1211
Container ID: {4A8BC390-2586-4E71-B642-C37D90E51A28}
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Device | OS friendly name → description; possibly empty/error | No | Each accepted present devnode. |
| Serial | Last component of USB/USBSTOR instance ID | Yes | Prefix begins `USB`, tail contains none of `&`, `.`, `{`; even empty/zero tails accepted. |
| Serial (device) | USB string descriptor serial | Yes | Exact driver-key association and byte-different from the instance tail, including generated tails. Match/failure/timeout adds no line. |
| Device Manufacturer / Device Product | Device-reported iManufacturer / iProduct strings, separate from the OS name | No | Nonzero descriptor index, nonempty valid UTF-16 without control characters or unavailable placeholders, complete port inventory, unique driver-key/devnode match and successful port/devnode rechecks. |
| Hardware ID | First `SPDRP_HARDWAREID` entry, normally `USB\VID_xxxx&PID_xxxx&REV_xxxx` (`USBSTOR\...` for storage devnodes); the model and firmware revision, the same on every unit | No | Each listed device whose property reads; a failure adds `SetupAPI HARDWAREID` to section diagnostics and no line. Compare uses it with Serial to look up the embedded shared-ID list. |
| Container ID | Windows PnP devnode's container GUID, in braces | Yes | Accepted devnode remains present and has a GUID-typed `DEVPKEY_Device_ContainerId` that is neither all-zero nor all-FF; firmware/bus-supplied versus Windows-generated origin is not determined. Shared container IDs can legitimately group functions of one physical device and are retained. |

**Sources/order.** Present all-class SetupAPI scan: instance ID → `SPDRP_FRIENDLYNAME` → `SPDRP_DEVICEDESC`. Independently enumerate hub interfaces; use `IOCTL_USB_GET_NODE_INFORMATION`, `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX`, driver-key-name query and `IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION`. Complete port/driver-key discovery precedes string requests; incomplete inventory omits descriptor enrichment with diagnostics. Read serial first, then manufacturer and product with the same first advertised nonzero/non-FFFF LANGID; associate only to a unique exact devnode `SPDRP_DRIVER`, recheck connection/driver key after each string and devnode identity/presence before rendering, reject ambiguous keys. Each verified string survives failures in another string read. Empty/unavailable descriptor strings and repeated-character serials are omitted with diagnostics. Equal serials from different devices are retained with a nonuniqueness diagnostic when each port/driver-key association is independently proven; serial equality never joins devices. Instance-derived serial stays primary because many devices have no readable descriptor serial. Generated instance tails still never produce `Serial`; such devnodes get a group only when their exact driver-key match supplies a valid byte-different device serial. No positional or VID/PID-only association is used. `SPDRP_HARDWAREID` is read after the device strings and before ContainerID. `SetupDiGetDevicePropertyW` reads ContainerID by exact present instance ID, with a 750 ms per-call wait and at most four retained property workers owning their device sets/buffers; missing/all-zero/all-FF properties are omitted, malformed types/sizes and other failures stay diagnostic-only and do not remove device strings.

**Admin/timing/limits.** Admin app; hub handles use `GENERIC_WRITE` for read-only descriptor IOCTLs, as in USBView. Elevated WP-A3 capture on the dev PC (2026-10-04): median 4 → 13 ms across five samples; three existing groups retained, two manufacturer/product pairs and three ContainerIDs added. Whole enrichment wait ≤750 ms (synchronous workers can finish later; BUSY covers the coordinator and every scoped lane, blocking a second scan until all return). After complete port discovery, verified strings are delivered immediately, so a later blocking request cannot withhold an earlier field past the wait cap. Not every USB device is shown: generated instance tails without an exact, differing descriptor serial remain filtered. Generated-tail descriptor-backed groups, differing device serials, hot-unplug, ambiguous keys, malformed strings/GUIDs, denied/unsupported properties and stuck-worker paths were not exercised on this hardware. Composite/bridge paths vary. Empty result is a blank body. Partial enumeration then failure keeps groups and adds `Error: Unable to retrieve USB information` and `Error: {E}`. Name-read failures can display `Device: {E}` before Serial. Optional hub failures go to helper diagnostics; ContainerID access-denied/unsupported/malformed failures keep their distinct API codes/details in section diagnostics. Windows PnP ContainerID groups functions and is not asserted to be a raw firmware identity.

**Concurrency/timing (2026-10-04).** Two port lanes per hub (`HUB_JOBS = 2`), limited to four active lanes for the entire scan (`SCAN_JOBS = 4`), share the existing 750 ms deadline. Two lanes let another port progress while one stalls; four lanes let another hub progress without creating a thread for every port. Each lane owns its hub handle and buffers, including while a synchronous IOCTL outlives the caller's wait. Per-hub atomic port allocation queries each port once; exact driver-key matching, ambiguous-key rejection, serial-first field order and per-string hotplug rechecks are unchanged. SetupAPI still supplies group/render order. Elevated five-sample `--time` medians on the same dev PC: 13 → 9 ms initially and in both paired repeats. The complete 531-byte USB body remained byte-identical, including all identities, names, separators and CRLF. The healthy-path gain is small; concurrency is retained for bounded progress under slow-port tails. **Untested hardware/fallback paths:** real stalled/denied/unsupported hub IOCTLs, BUSY retention across a stuck refresh, hot-unplug, duplicate driver keys, composite/bridge ambiguity, malformed strings and Windows 10. The current captures verify healthy attached devices only.

**AD:** 01–03, 07, 46, 71, 72, 93, 95–97. **Not built:** parent/composite-function inference beyond exact driver-key association; additional LANGID selection beyond the first advertised language.

## GPU INFO

[Provider](src/hw/gpu.rs), [NVIDIA helper](src/win/nvidia.rs).

```text
GPU 0
└── NVIDIA GeForce RTX 3070
    └── UUID: GPU-9e521d74-03ba-4c68-a27f-81d639b504ce

Board Serial Number: 032482719635
Serial Number: 032482719635
PDI: 08F47A2196BC3D50
Board Part Number: 900-1G141-2530-000
VBIOS Version: 94.04.3A.00.71

GPU 1
└── Intel(R) UHD Graphics 770
    ├── PCI\VEN_8086&DEV_4680&SUBSYS_86941043&REV_0C\3&74B19D2A&0&10
    └── Hardware ID: PCI\VEN_8086&DEV_4680&SUBSYS_86941043&REV_0C
```

| Line/label | Meaning | ID | Appears when |
|---|---|---|---|
| GPU n / tree name | NVIDIA index/name or appended WMI adapter index/name | No | Each selected adapter. |
| UUID | NVIDIA vendor-reported UUID | Yes | Successful NVIDIA source supplies a valid `GPU-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx` UUID, without a repeated hex digit payload or duplication across GPUs. |
| Serial Number / GPU n Serial Number | NVML board/module serial, per GPU | Yes | NVML supplies a printable valid string that is neither empty, whitespace, zero-only nor one repeated character after trimming, and is not duplicated across GPUs. |
| PDI / GPU n PDI | NVML physical device identifier, sixteen uppercase hexadecimal digits | Yes | Optional versioned PDI query succeeds on a supported GPU/driver; bytes are not all identical and the value is not duplicated across GPUs. |
| Board Part Number / GPU n Board Part Number | NVML board part number, distinct from NVAPI BoardNum | Yes | NVML supplies a printable valid string that is neither empty, whitespace nor zero-only after trimming. |
| VBIOS Version / GPU n VBIOS Version | NVML firmware version | No | NVML supplies a nonempty printable valid string. |
| Board Serial Number / GPU n Board Serial Number | NVAPI 16-byte BoardNum, ASCII or separator-free uppercase hex | Yes for value; no for error | Proven complete unique PCI-bus match across both whole lists and meaningful bytes, excluding repeated byte/character placeholders and duplicate board serials; multi-GPU also requires complete unique domain-zero PCI BDF joins to WMI rows. Changed/incomplete NVML counts invalidate PCI joins while retaining readable fields. Single-GPU label stays unchanged; error can use `Unavailable (E)`. |
| Unlabeled PNP tree line | WMI PNPDeviceID | Yes | Each fallback/additional adapter. |
| Hardware ID | First SetupAPI hardware ID | Yes | Matching cached map entry. |

**Sources/order.** NVIDIA: NVML from System32 `nvml.dll` → `%ProgramW6432%\NVIDIA Corporation\NVSMI\nvml.dll` → `nvidia-smi.exe -L` at those locations. NVML enumerates every device with count/handle-by-index, then independently runtime-resolves name, UUID, serial, PDI, VBIOS and board-part queries. PDI uses the aligned versioned `nvmlPdi_v1_t` ABI (`sizeof | 1 << 24`); a changed returned version is rejected. Missing symbols, `NOT_SUPPORTED`, access denial, malformed/empty strings and other statuses omit only the affected field and remain distinct diagnostics; name failure uses `Unknown`, UUID failure omits that leaf, handle failure retains other devices. NVML rechecks its count after enumeration; changed counts, unreadable or duplicate handles invalidate board correlation without discarding readable fields. Optional PCI query correlates NVAPI `GetBusId/GetBoardInfo` from System32 `nvapi64.dll`. All libraries are runtime-loaded. `root\cimv2:Win32_VideoController` always supplies other adapters or complete fallback; represented NVIDIA rows are suppressed only by unique exact PCI BDF joins, unmatched or ambiguous adapters retained with diagnostics. NVIDIA/WMI count disagreement is diagnosed; a single-GPU board join also rejects excess NVIDIA WMI rows. For multi-GPU board association, exact WMI PNP instance IDs open SetupAPI devnodes; bus/address DWORDs and the documented PCI location string prove domain-zero BDFs. Unrecognized/localized or nonzero-segment location strings fail the join conservatively. PNP IDs enrich through shared SetupAPI. Vendor API keeps NVIDIA UUID coverage; WMI retains other inventory. NVML, SMI and WMI GPU lists are capped at 256, NVAPI at 64; additional WMI groups start after the highest readable NVIDIA index so a failed handle cannot duplicate a group label.

**Admin/timing/limits.** Admin app; vendor driver required. Elevated single-GPU measurement (2026-10-04, WP-A2 round 2): GPU median 31 ms before and 31 ms after; the original GPU section body is byte-identical after excluding the new blank-separated PDI/VBIOS detail block. Consumer-board serial was zero-only and board part empty; both lines were omitted, each with one value-free `placeholder` diagnostic. Empty, whitespace and zero-only serial/board-part strings are placeholders (zero-only check after trimming); valid string bytes are retained. All serial/PDI/UUID/board-part/board-serial values use `id_value`; live UUID/PDI and fabricated optional values passed masking checks, preserving the four-character threshold, whole-token boundaries and case-sensitive matching. VBIOS is not an ID. Other-vendor timing unverified. `nvidia-smi` identity/PCI commands keep their parser/output and share one 15 s budget across all fallback paths; canonicalized case-insensitive executable paths are attempted once. Vendor DLL calls remain bounded only by the outer 60 s collection deadline. Zero/NUL/whitespace board values omitted; binary values become 32 hex digits. Matching requires complete GPU/bus lists, equal counts, unique bus IDs and zero PCI domains; a failed optional board value retains its proven bus so another matched GPU's board survives. All NVIDIA name/UUID groups remain byte-identical and together, then one empty line before the per-GPU detail block, then AD-14 extra adapters. Within the block, GPUs follow NVIDIA index order; each existing board serial line comes first with unchanged bytes, followed by Serial Number, PDI, Board Part Number and VBIOS Version when present. Exactly one NVIDIA GPU uses plain labels; two or more prefix every detail line with `GPU {n} `. NVML details still appear when a GPU has no board line. If the block has no lines, no empty line is added. Existing board-failure text and independent WMI fallback remain unchanged. No live AMD/Intel manufacturing UUID source implemented. **Untested hardware/paths:** real multi-GPU, no-NVIDIA, populated NVML serial/board part, missing-symbol/unsupported/access-denied APIs, nonzero PCI domains, localized location strings and duplicate-path/timeout `nvidia-smi` fallback. Scratch-only checks cover single/multi-GPU rendering, no-board/empty-block cases, placeholder parsing and masking. Empty inventory: `No GPU detected.` WMI enrichment failure after native output: `WMI query failed: Win32_VideoController: {E}`.

**AD:** 01–03, 12–16, 46, 110–115. **Not built:** AMD ADL/ADLX or D3DKMT UUID research — vendor inventory; optional APIs/hardware validation cost. DXGI LUID is session-local adapter identity, not a manufacturing UUID replacement.

## MONITOR INFORMATION

[Provider](src/hw/monitor.rs), [EDID parser](src/win/edid.rs).

```text
Count: 1 monitor(s) found:

Manufacturer: DEL
Model: DELL U2723QE
Serial Number: 8VJ6M42
Product Code: A1F4
Manufacturing Date: Week 18, 2024
EDID Serial (numeric): 1937468251
EDID Serial (text, registry): 8VJ6M47
EDID Product Code (registry): A1F5
EDID Manufacturer (registry): ACR
EDID Model (registry): XV272U
EDID Manufacturing Date (registry): Week 19, 2024
EDID Override Key: Present (registry; effective override not verified)
EDID Manufacturer OUI (block 1, CTA-861): 00-10-FA
EDID Model (block 1, CTA-861): DELL U2723QE
EDID Manufacturer (block 2, DisplayID): DEL
EDID Product Code (block 2, DisplayID): A1F4
EDID Serial (block 2, DisplayID): 1937468297
EDID Model (block 2, DisplayID): U2723QE
EDID Serial (block 2, DisplayID): 8VJ6M49
```

This deliberately illustrates differing WMI and cached registry values, not one verified physical monitor identity.

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Count | WMI row count or retained valid registry instances | No | Nonempty inventory; fallback adds `(from registry):`. |
| Manufacturer / Model | WMI maker/friendly name, or EDID maker/model descriptor | No | Nonempty WMI string; registry manufacturer always, descriptors when nonempty. |
| Serial Number | WMI text serial or EDID 0xFF descriptor | Yes | Nonempty decoded text. |
| Product Code | WMI ProductCodeID text | No | Nonempty WMI value; no unqualified fallback product-code line. |
| Manufacturing Date | WMI week/year | No | Both properties non-null. |
| EDID Serial (numeric) | EDID little-endian 32-bit serial, decimal | Yes | Neither 0, 0xFFFFFFFF nor 0x01010101. |
| Presence | `Not connected` | No | Registry fallback only, successful present-ID snapshot lacks this exact instance. |
| EDID Serial (text, registry) | Cached descriptor serial | Yes | Not exactly equal to a Serial Number already shown; normally absent in registry fallback because that serial is already printed. |
| EDID Product Code (registry) | 16-bit code as four uppercase hex digits | No | Missing/different from WMI; always in valid registry fallback. |
| EDID Manufacturer / Model (registry) | Cached manufacturer/model | No | WMI path only, missing/different; fallback already prints these unqualified. |
| EDID Manufacturing Date (registry) | Parsed week/year or `{year} (week unspecified)` | No | Valid date, missing/different from WMI; always in valid fallback. |
| EDID Model Year (registry) | EDID 1.4 week 255 model year | No | Valid model-year encoding; alternative to registry manufacture date. |
| EDID Override Key | Presence of exact-instance override key | No | Key opens; effective override is unverified. |
| EDID Serial (block {n}, DisplayID) | Product Identification little-endian UInt32 serial, or 1.x Product Serial Number ASCII descriptor | Yes | Valid block/descriptor; numeric zero or empty text omitted. Unlike the base parser, no other numeric placeholders are suppressed. |
| EDID Manufacturer (block {n}, DisplayID) | Three uppercase ASCII PNP manufacturer letters | No | DisplayID 1.x Product Identification tag 0x00, revision 0. |
| EDID Manufacturer OUI (block {n}, DisplayID) | Three-byte IEEE OUI, in stored first-to-third order | No | DisplayID 2.0 structure, Product Identification tag 0x20 revision 0; not zero/all-ones. Fabricated-context example: `00-10-FA`. |
| EDID Product Code / Model (block {n}, DisplayID) | Four-digit uppercase little-endian product code / bounded printable ASCII product name | No | Valid product descriptor; model omitted when empty/malformed, independently of fixed fields. |
| EDID Manufacturer OUI / Model (block {n}, CTA-861) | Product Information block CID/OUI, least-significant byte first / optional ASCII product name | No | CTA revision 3 extended tag 0x21; manufacturer present without version, model only for version 0. Zero/all-ones OUI omitted. |

**Sources/order.** `root\wmi:WmiMonitorID` with no Active filter → registry inventory when query fails or returns zero rows. WMI UInt16 arrays discard all NUL elements; no placeholder/whitespace cleanup. Enrichment maps `InstanceName` (strip trailing `_0`) to exact HKLM `SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{instance}\Device Parameters\EDID`; never borrow another same-brand monitor. Fallback enumerates all cached DISPLAY instances in registry order, parses base blocks, then checks shared present IDs. Override detection opens that instance's `Device Parameters\EDID_OVERRIDE`. Preserve WMI values and add only missing/different registry fields; registry is cached data, not fresh EEPROM.

Extension enrichment follows all existing lines in each WMI monitor group. Match the complete `InstanceName` case-insensitively to exactly one `root\wmi:WmiMonitorDescriptorMethods` row, require unique monitor instances and descriptor object paths, and call `WmiGetMonitorRawEEdidV1Block` with a CIM UInt8 `BlockId`. Ambiguity omits extension values with diagnostics. Read driver block 0 for the expected extension count, then blocks 1 through that count (cap 32), ending that monitor's sequence on method failure; undeclared extra driver blocks are not queried or trusted. Registry fallback remains base-block-only. No extension value replaces or deduplicates a base value; serials repeated across distinct monitors are omitted with implausibility diagnostics, while same-monitor descriptor order and context remain. Numeric zero/all-ones serials and repeated-character or known placeholder text serials are omitted with diagnostics. Driver-exposed bytes are not a guaranteed fresh physical DDC read. Native providers may omit `ReturnValue`; the additive input-aware helper checks it when present and always propagates COM errors. The existing no-input helper, including TPM, is unchanged.

**Extension validation/specification.** Require exactly 128 bytes and a zero modulo-256 EDID checksum. Tag 0x70 is DisplayID: structures 0x10–0x13 and 0x20 only; require its independent section checksum and payload length at most 121. Product tags 0x00 (1.x) and 0x20 (2.0) are version-gated, revision 0, at least 12 payload bytes; validate the declared name length separately. Tag 0x0A is the 1.x serial-text descriptor. Tag 0x02 is CTA-861 revision 3: bound its data-block collection before parsing extended tag 0x21 (PIDB), with optional version 0 and at most 25 name bytes. Other timing, capability and opaque vendor payloads are not interpreted as identity. Text must be printable ASCII after outer trailing whitespace/NUL padding; malformed text contributes only diagnostics. Serials use `Out::id`, so existing masking applies to values of at least four characters, with case-sensitive whole-token matching; shorter values retain the existing masking limitation. Manufacturer, product code and model are context, not per-unit IDs.

References: [Microsoft WMI method](https://learn.microsoft.com/en-us/windows/win32/wmicoreprov/wmigetmonitorraweedidv1block-wmimonitordescriptormethods); [VESA DisplayID v2.1a](https://vesa.app.box.com/s/uf8t0mbo79enb1r4xlxr7zdwvgnoi12n/file/1476779114121), section 2.1 and tables 4-1 through 4-6; CTA-861.7 section 7.5.20/table 122, identified by [VESA's standards reference](https://vesa.org/faqs/); [edid-decode versioned tag/parser reference](https://android.googlesource.com/platform/external/edid-decode/+/9e5323dfc606646b2c5a179562f587c1ac14761d/parse-displayid-block.cpp).

**Admin/timing/limits.** Admin app; registry/driver data. Extension work has one 2-second total section budget, including worker-local COM connection, query and all method calls. The receiver retains completed blocks and base fields on timeout; failures (absent, unsupported, denied, malformed and timeout) go only to diagnostics. A synchronous WMI call may outlive the budget; it is not joined, and an active-worker guard prevents accumulating abandoned workers across refreshes. No further call starts after the deadline. Base-block behavior remains: invalid header rejects a group; bad checksum retains identity with diagnostics. Reserved dates omitted. Historic disconnected EDIDs remain in fallback. Invalid WMI detail gives `Error: Error reading monitor details: {E}`; registry scan errors trail valid groups as `Error: {E}`, optional missing keys normally omitted. No valid inventory: `No monitors detected. Please ensure your display drivers are properly installed.`

**2026-10-04 elevated verification.** Supplied baseline median 4 ms → final candidate median 71 ms (five samples via `--time`); final monitor-only dump 52 ms (earlier cold run 99 ms, median 73 ms). Three monitors each returned two extensions, tags 0x02 and 0x70. DisplayID structure 0x12 timing blocks supplied no supported identity fields; one had a valid outer checksum but invalid inner checksum, correctly diagnostic-only. Monitor section (482 bytes including terminal CRLF) and TPM section (315 bytes) were byte-identical to baseline; monitor-only/full monitor bodies also matched. Captures stay in session temp `opencode/wp-a4`. Final `check.ps1` passed formatting, clippy, 133 enabled tests, release build and resource versions, then stopped at the shared-build import allow-list (`propsys.dll`, outside WP-A4); the manifest step did not run. **Untested on hardware:** identity-bearing DisplayID 1.x product/serial blocks, DisplayID 2.0 products and CTA PIDB; absent/unsupported/access-denied/timeout, 32-block cap and registry-fallback paths. Fabricated parser fixtures cover checksum, framing, version/tag/revision, endian and text validation; a fabricated rendering check confirms serial masking.

**AD:** 01–03, 17–19, 46–48, 81, 82, 105–109. **Not built:** DisplayConfig topology or vendor DDC/I²C read — path correlation or closer device data; driver/dock/KVM compatibility cost, untested. DisplayConfig target names do not supply raw EDID serials.

## NETWORK ADAPTERS (NIC's)

[Provider](src/hw/network.rs), [IP Helper](src/win/iphlp.rs), [NDIS OID](src/win/ndis.rs).

```text
Name: Intel(R) Ethernet Controller I225-V
Product Name: Intel(R) Ethernet Controller I225-V
Device ID: 7
Adapter Type: Ethernet
Hardware ID: PCI\VEN_8086&DEV_15F3&SUBSYS_87D21043&REV_03
MAC Address (Overridden): 02:7C:39:61:B4:8E
Permanent MAC: 3C:FD:FE:72:19:A6
Permanent MAC (OID): 3C:FD:FE:72:19:A6
Interface GUID: {7B2E4C19-5A3D-4F80-9C61-2E8D4A7B1F03}
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Name / Product Name | WMI names | No | Every accepted adapter. |
| Device ID | WMI DeviceID, not interface index | No | Every accepted adapter. |
| Adapter Type | Simplified WiFi/Ethernet/Bluetooth/uppercase kind | No | Every accepted adapter. |
| Hardware ID | First SetupAPI hardware ID | Yes | Cached PNP match exists. |
| MAC Address / MAC Address (Overridden) | WMI current address | Yes | Every accepted adapter, even empty. |
| Permanent MAC | Driver-reported permanent address or `Unavailable` | Yes for address; no for unavailable | Every accepted adapter. |
| Permanent MAC (OID) | Six-byte driver-reported `OID_802_3_PERMANENT_ADDRESS`, uppercase colon-separated | Yes | Complete interface enumeration proves a unique present miniport/WMI instance match. Exactly six nonzero unicast bytes, not shared by another adapter, agreeing with a known GetIfTable2 permanent address. Immediately after Permanent MAC; absent on OID failure. |
| Interface GUID | `Win32_NetworkAdapter.GUID`, which is the adapter's NetCfgInstanceId (same value as `Get-NetAdapter` InterfaceGuid), as stored; a per-install adapter ID, regenerated when the driver instance is reinstalled | Yes | Last line of every adapter block, after any `MAC override lookup` note; `Not present` when WMI has no GUID. |

**Sources/order.** Inventory/names/type/DeviceID/current MAC: `root\cimv2:Win32_NetworkAdapter`; hardware ID: shared SetupAPI by PNPDeviceID. Permanent MAC: `GetIfTable2.PermanentPhysicalAddress`, matched uniquely to WMI GUID, nonzero and ≤32 bytes. If permanent known, case-insensitive current/permanent inequality selects Overridden (empty current does not). Otherwise registry `NetworkAddress` presence determines that label: HKLM `SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}\{numeric subkey}`, using DeviceInstanceID exact or MatchingDeviceId prefix matching. Effective comparison takes precedence over stale registry config. Native-only replacement was rejected because it did not preserve all WMI fields with useful speed gain.

**OID corroboration/source priority.** SetupAPI enumerates present `GUID_NDIS_LAN_CLASS` miniport interfaces and obtains each interface's associated device instance ID. Exact case-insensitive PNPDeviceID matching selects accepted WMI adapters; multiple matching interfaces or WMI adapters suppress that adapter's OID line with an ambiguity diagnostic. Complete, strictly decoded interface enumeration precedes all OID requests, so a stalled request cannot hide a duplicate interface. Read-only `IOCTL_NDIS_QUERY_GLOBAL_STATS` requests only `OID_802_3_PERMANENT_ADDRESS`. Its value never selects the Overridden label or replaces an unavailable GetIfTable2 value. Exactly six nonzero unicast bytes are required; locally administered unicast addresses are accepted. Zero/broadcast/multicast addresses and addresses shared by different adapters suppress only the OID line with an implausibility diagnostic. Disagreement with a known GetIfTable2 permanent address still shows the OID line (AD-94: the difference is the evidence) and adds a `disagreement` diagnostic. OID agreement is corroboration from the miniport, not independent EEPROM/factory authenticity. The IOCTL is deprecated and Wi-Fi behavior can differ. Absent interface, unsupported IOCTL/OID, access denial, malformed response, enumeration/open failure, and timeout remain diagnostics only; Win32 error codes are retained without device identifiers. Existing WMI, GetIfTable2, registry, and hardware-ID results survive every OID failure.

**Admin/timing/limits.** Admin app; WMI/driver/registry. Elevated WP-A5 measurement on 2026-10-04: section median 118 ms baseline → 119 ms final (initial after run: 126 ms), Mellanox ConnectX-3 Ethernet Adapter; OID and GetIfTable2 agree. Existing section bytes match after removing the one OID line. The OID scan waits at most 750 ms total and retains completed results; synchronous calls cannot be forcibly stopped, so a worker owns its buffers/handles until return and a busy guard caps outstanding scans at one. Enumeration is capped at 1024 interfaces and interface-detail allocation at 64 KiB. Wi-Fi, other NIC vendors, multiple NICs, disagreement, absent/unsupported/denied/malformed responses, hotplug, timeout and repeated-collection busy paths remain untested on hardware. Requires non-null MAC, PhysicalAdapter not false, PCI/USB-like bus (or MLX4/MLX5), physical Ethernet/WiFi type (or Mellanox), and no virtual/VPN/TAP/TUN/bridge/security-client keyword in name/product. This is a heuristic, not complete physical inventory; empty accepted set leaves a blank body. Permanent address remains a miniport report, not EEPROM proof. Registry fallback can match stale/prefix entries. Failures can add `MAC override lookup: {E}` or `Hardware ID lookup: {E}`.

Excluded name/product substrings (case-insensitive): VIRTUAL, VPN, TAP, TUN, TUNNEL, VMWARE, HYPER-V, VIRTUALBOX, CISCO, CHECKPOINT, FORTINET, JUNIPER, CITRIX, SOFTETHER, OPENVPN, WIREGUARD, GHOST, HAMACHI, NDIS, BRIDGE, LOOPBACK. Bus accepts PNP prefixes `PCI\`, `USB\`, `MLX4\`, `MLX5\` or embedded `PCI_`/`USB_`.

**AD:** 01–03, 20, 46, 94. **Not built:** Vendor NIC NVM/EEPROM or PCIe DSN — possible factory inventory; vendor-specific access/optional capability and driver research cost, untested.

## BLUETOOTH ADAPTERS

[Provider](src/hw/bluetooth.rs), [radio helper](src/win/bluetooth.rs).

```text
Adapter: WORKSTATION-K731
MAC Address: 3C:FD:FE:85:27:B1
```

| Label | Meaning | ID | Appears when |
|---|---|---|---|
| Adapter | Native radio `szName`, WMI device name, or generic fallback | No | Each selected radio/adapter. |
| MAC Address | Local radio address / legacy registry address | Yes for address | Each adapter; literal `MAC not available` is unmarked. |

**Sources/order.** Runtime-loaded `BluetoothApis.dll`: `BluetoothFindFirstRadio/NextRadio` + per-handle `BluetoothGetRadioInfo`. Any successful radios print their own names/addresses and unresolved radio errors. With no usable radios: all-device SetupAPI precheck rules out impossible WMI scans → `root\cimv2:Win32_PnPEntity` where PNPDeviceID LIKE `USB%` and Name LIKE `%Bluetooth%`, with legacy registry address → registry alone → WMI Service=`BTHUSB` without address. Registry: HKLM `SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Bluetooth Host Controller\LocalRadioAddress`. Native six-byte address reversed to uppercase colon notation; fallback reverses the entire registry value when length ≥6. Native per-radio pairing retains each radio address. The USB-name WMI fallback uses the global registry address only when exactly one adapter is returned; with multiple adapters it prints `MAC not available` for each.

**Admin/timing/limits.** Admin app; local radio APIs. Latest ~52 ms on no-radio hardware. **F-06a open:** native `szName` may be the PC/radio name, not adapter model; successful radio naming/address path unverified on a Bluetooth-equipped laptop. Fallback can include historical devices. A global address is never assigned to multiple returned adapters. No adapters gives `No Bluetooth adapters detected.` Unresolved errors can appear as `Error: {E}`.

**AD:** 01–03, 08, 46. **Not built:** exact radio-interface SetupAPI friendly-name correlation — adapter model instead of possible host name; hardware association and laptop evidence cost. Extra controller metadata — vendor/revision context; API/presentation validation cost. Remote BLE devices are outside this local-adapter section.

## BATTERY

[Provider](src/hw/battery.rs), [battery helper](src/win/battery.rs), [type-22 decoder](src/win/firmware.rs).

```text
Battery: #1
Battery Name: L18M3P73
Battery Manufacturer: SMP
Battery Manufacture Date: 2024-02-29
Battery Serial: BAT2402A7381
Battery Unique ID: SMP-L18M3P73-20240229-4A37
----------------------------------------
SMBIOS Battery: #1
Battery Name (SMBIOS): L18M3P73
Battery Manufacturer (SMBIOS): SMP
Battery Manufacture Date (SMBIOS): 2024-02-29
Battery Serial (SMBIOS): 4A37
```

| Line/label | Meaning | ID | Appears when |
|---|---|---|---|
| Battery: #n | Present battery interface, in exact interface-path sort order | No | A nonzero tag or unresolved per-interface failure. Paths/tags are not displayed. |
| Battery Name / Battery Manufacturer | Driver-reported device and manufacturer names | No | Independent `BatteryDeviceName` / `BatteryManufactureName` queries return nonempty strings. |
| Battery Manufacture Date | Driver-reported date, `YYYY-MM-DD` | No | `BatteryManufactureDate` returns a valid nonzero calendar date no later than the current local date. |
| Battery Serial / Battery Unique ID | Driver serial / complete case-sensitive tracking token | Yes | `BatterySerialNumber` / `BatteryUniqueID` returns a nonempty, non-placeholder string; repeated-character values and values repeated on distinct battery interfaces are omitted with diagnostics. |
| SMBIOS Battery: #n | Independent firmware record, in SMBIOS table order | No | Each type-22 record; no guessed interface association. |
| Battery Name (SMBIOS) / Battery Manufacturer (SMBIOS) | Type-22 string-index fields at 08h / 05h | No | Referenced string is nonempty. |
| Battery Manufacture Date (SMBIOS) | Type-22 manufacture-date string, or decoded SBDS date | No | String index at 06h is nonzero with a recognized `YYYY-MM-DD`, `YYYY/MM/DD` or `MM/DD/YYYY` calendar date, or SMBIOS 2.2+ index zero selects the valid packed date at 12h; future dates are omitted. SBDS uses bits 15:9 = year minus 1980, 8:5 = month, 4:0 = day; decoded format is `YYYY-MM-DD`. |
| Battery Serial (SMBIOS) | Type-22 serial string, or four uppercase SBDS hex digits | Yes | Serial index at 07h is nonzero with a non-placeholder, non-repeated-character string, or SMBIOS 2.2+ index zero selects the 16-bit word at 10h (including `0000`). Omitted with diagnostics when repeated on distinct firmware records or byte-identical to a successfully reported IOCTL serial; no association is claimed. |
| No batteries detected. | Successful empty interface/tag inventory and no type-22 records | No | Both sources succeed with no battery records. |
| {Label}: Unavailable ({E}) | Independent field/source failure | No | Unresolved battery field, `Battery Information`, `Battery Tag Verification`, `Battery Enumeration`, or `SMBIOS Battery` failure. Other successful fields/records remain. |

**Sources/order.** CfgMgr32 present interface list for `GUID_DEVICE_BATTERY` (not the setup-class GUID) → read-only `GENERIC_READ` handle → `IOCTL_BATTERY_QUERY_TAG` with zero requested wait → five independent `IOCTL_BATTERY_QUERY_INFORMATION` queries, then tag recheck. The manufacturer information-level name in the SDK is `BatteryManufactureName`. A stale-tag response (`ERROR_NO_SUCH_DEVICE`, or `ERROR_FILE_NOT_FOUND` on Windows 10 1809 and earlier), or changed final tag, discards that attempt's snapshot and retries the entire pack once; retry failures remain diagnostic. This prevents mixing fields from different packs. A missing/zero tag omits an empty battery slot. The shared cached RSMB snapshot independently supplies every type-22 record even if interface enumeration/open/query fails. String serial/date take priority over SBDS; nonzero invalid string indexes report malformed data rather than falling through to SBDS. Other SMBIOS types and decoding remain unchanged. No WMI or process fallback, battery writes, charging changes or kernel driver. Serial, unique ID and SMBIOS serial use `Out::id`; the full tracking token retains its casing and punctuation for the existing minimum-four-character, whole-token masking rules.

**Admin/timing/limits.** Admin app; each IOCTL caller waits at most 500 ms. A detached worker retains the handle and buffers until a late driver call returns; timeout does not cancel the OS call. The section inherits the 60-second provider deadline. Interface list limited to 65536 UTF-16 units, 64 interfaces and three growth attempts; string replies limited to 65536 bytes. Empty strings/zero dates omit optional fields with diagnostics. Unsupported optional queries, access-denied, timeout, malformed UTF-16/control characters, bad lengths/indexes/dates and other errors preserve their distinct diagnostics and show `Unavailable` independently. No identifier values appear in generated error text. Four-digit SBDS serials are not individually unique; manufacturer/name/date provide context. Firmware records need not represent currently installed packs; no documented join binds them to Windows interfaces. **Untested:** battery-equipped hardware, successful IOCTL fields, replacement/stale-tag retries (including older Windows), access denial, unsupported queries, driver timeout, and real type-22/SBDS data. Fabricated parser checks cover string priority, SBDS serial/date encoding, leap years, bad indexes and truncated records.

Elevated desktop verification on 2026-10-04: exact body `No batteries detected.` plus CRLF, no fallback/helper diagnostics, and zero type-22 records in the raw RSMB capture. Section-only dump 0 ms; existing `--time` mode five-run median 0 ms at integer-ms resolution. These observations verify absence on this desktop, not a successful battery-query benchmark. All real captures remain in session temp.

**AD:** 01–03, 46, 123.

Enumeration has a two-second caller bound, each interface snapshot including opening has an eight-second bound, and the driver scan has a 15-second total budget that retains completed batteries. Workers catch panics and retain in-flight storage. Duplicate interface paths, malformed list terminators and nonzero data after a UTF-16 string terminator are rejected. An unresolved final tag check discards unverified fields and keeps `Battery Tag Verification: Unavailable ({E})`; empty bays leave absence diagnostics.

## ARP INFO/CACHE

[Provider](src/hw/arp.rs), [IP Helper](src/win/iphlp.rs), [registry](src/win/registry.rs).

```text
[Ethernet]
MAC: 3C:FD:FE:69:42:B8 | IP: 192.0.2.31
MAC: 00:1B:21:73:95:C4 | IPv6: 2001:db8::31

[vEthernet (WSL)] (Virtual)
MAC: 02:41:67:93:A8:2C | IP: 198.51.100.26

[Saved networks]
Network: Home-5G
├── Profile GUID: {A71C3E52-90B4-4F6D-8C2A-3D5E7B1F9046}
└── Gateway: 2C:3A:FD:51:7E:02
Network: Office
└── Profile GUID: {5E9B2D47-1C8A-4F36-B0D2-7A4C9E1F3B85}
```

| Line/label | Meaning | ID | Appears when |
|---|---|---|---|
| `[name]` / `[Interface #n]` | Interface friendly name or numeric fallback | No | Each native group; ascending interface index. |
| `(Virtual)` | Name-keyword classification | No | vEthernet/Loopback/WSL/Docker/Hyper-V/VPN/VMware/VirtualBox match. |
| Dynamic ARP Entries: | Ungrouped fallback heading | No | `arp.exe` has at least one accepted row. |
| MAC | Neighbor-cache link-layer address | Yes | Relevant native row or accepted `arp.exe` row. |
| IP / IPv6 | Neighbor address, IPv6 without scope ID | Yes | With MAC; IPv4 before IPv6, then textual address sort on native path. |
| Status | `No relevant dynamic ARP entries found.` | No | No accepted rows; text is legacy, native path also retains permanent/unreachable states. |
| `[Saved networks]` | Trailing group of saved Windows network profiles, after a blank line | No | At least one profile exists, or the profile list read fails with an error other than not present. |
| Network | Saved profile name (`ProfileName`) or `Unavailable (E)` | Yes when read (marked only so Mask IDs hides personal Wi-Fi names; compare keeps `Network` a neutral label) | One block per profile (parent line), registry enumeration order. |
| Profile GUID | Network profile key name: a per-install profile ID Windows creates when it first joins that network | Yes | Child line of every profile block. |
| Gateway | Default gateway MAC recorded for that profile (uppercase, colon-separated). Network context: the router's address, shared by every PC on that network, not a PC identifier; compare must not treat it as one | Yes (marked so Mask IDs hides it) | A signature for the profile has a nonzero `DefaultGatewayMac`; repeated once per distinct gateway, absent otherwise; child lines after Profile GUID. |
| Saved networks | `Unavailable (E)` | No | The profile list cannot be read. |

**Sources/order.** `GetIpNetTable2(AF_UNSPEC)` → absolute System32 `arp.exe -a` only on API failure, not empty success. `GetAdaptersAddresses` maps both IPv4/IPv6 interface indices to names; failure retains numbered groups plus `Interface name lookup: {E}`. Native filtering drops only Incomplete state, empty/all-zero physical address and multicast/broadcast MACs (low bit of first byte). `arp.exe` parser instead accepts English, case-sensitive `dynamic` lines and excludes interface headers, broadcast/IPv4 multicast and `static` lines; it does not group/sort or provide equivalent IPv6 coverage. Both are OS cache sources; no firmware replacement exists. Saved networks: HKLM `SOFTWARE\Microsoft\Windows NT\CurrentVersion\NetworkList\Profiles\{guid}` (`ProfileName`) joined case-insensitively with `...\NetworkList\Signatures\{Managed,Unmanaged}\*` (`ProfileGuid`, REG_BINARY `DefaultGatewayMac`). A missing Profiles key omits the group; a missing Signatures subkey only drops gateways (other signature errors stay in diagnostics). The compare parser keeps ARP as one flat entity; the group heading has no colon, so its rows append after the cache rows.

**Admin/timing/limits.** Admin app; cache reads. Latest logged native 2–3 ms, fallback ~43 ms; process capped at 10 s. Volatile peer entries are not local NIC permanent addresses. Localized arp output is unverified. Final failure: `Error: Unable to retrieve ARP information: {E}`. The body is trimmed at end.

**AD:** 01–03, 21, 46; OPT-9 keeps native permanent/unreachable states. **Not built:** explicit neighbor state/source labels — explains stale/permanent entries; small formatting/AD cost. Active peer discovery would change the question and create traffic; outside current collection.

## Adding a new identifier

1. Read this reference and the relevant `src/hw/{section}.rs` (disk uses `src/hw/disk/`). Put OS calls and bounded parsers in `src/win/`; reuse `Ctx` and existing sources where appropriate. Preserve public signatures and current inventory/order.
2. State what the value identifies and how it associates to the exact device. Keep different layers/sources under different labels. Treat absence, unsupported, access denied, timeout and malformed data separately; keep fallback diagnostics.
3. Mark values with `Out::id(label, value)`, `combined`'s `true`, or `id_value(value)` for free-layout text. Verify Mask IDs and text-export comparison label coverage on the real resulting output; account for the four-character/token-boundary rules.
4. Capture **elevated before/after** reports and diagnostics privately with the same hardware/build conditions. Byte-diff section bodies, IDs, groups, padding and order; identify volatile cache lines separately. Measure section timing with the existing timing mode, including fallback/failure paths. Use fabricated fixtures only where real checks cannot reliably prove parser/security boundaries.
5. Propose an AD row for each intentional visible difference; the orchestrator owns approval. Keep unchanged fields byte-identical. Verify relevant real paths plus the normal code-change gates (`app/rust/scripts/check.ps1` from the repository root); name untested hardware/fallback coverage.
6. Update this file in the same commit: shown lines, marking, source priority, conditions, limits and measured timing. Every public example must be independently fabricated with realistic vendor formats; never copy real capture values.

## Not collected (by design or deferred scope)

- **Non-admin compatibility paths:** outside the administrator-only product contract; no handle tweaks/fallbacks solely for non-admin collection.
- **Arbitrary kernel/physical memory or register reads:** no collection driver is shipped. Source-first user-mode reads remain preferred; research a narrow signed driver only for a concrete source inaccessible from user mode.
- **Raw SPD, PPIN, PCIe DSN, NIC EEPROM/NVM:** deferred, hardware-specific privileged interfaces and lifecycle/security costs; no generic universal manufacturing-ID guarantee.
- **TPM private keys, provisioning/clearing, attestation and certificate-chain/key-binding validation:** this collection reports status/public EK metadata; it does not prove possession or trust. Native helper does not create a key.
- **Remote Bluetooth/BLE device inventory or active network probing:** scope is local adapters and existing neighbor-cache state.
- **Arbitrary UEFI variables (only BootCurrent, BootOrder, the Boot#### entries they name, and the TPM `OfflineUniqueIDEKPub`/`OfflineUniqueIDRandomSeed` copies are read; never `UnlockIDCopy`), firmware-memory dumps in the normal report, EDID extension data beyond the product identity in MONITOR INFORMATION, and raw live DDC reads:** deferred or separate diagnostics/research; current firmware/EDID collection is explicitly scoped above. `--dump-raw-smbios` is a separate read-only diagnostic command, not a shown section field.
- **Universal CPU/GPU manufacturing serial:** available source fields are reported with their own semantics. ProcessorId/CPUID signature, GPU PNP IDs and DXGI LUID do not establish one.
