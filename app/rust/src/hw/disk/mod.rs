//! DISK DRIVES: section collection and source enrichment.

mod formatting;
mod sources;
#[cfg(test)]
mod tests;

use crate::{
    hw::{Ctx, first_ok},
    report::{Out, trim_net},
    win::{
        self, Error, storage,
        wmi::{self, Namespace},
    },
};
use formatting::{
    add_storage_identifiers, convert_unique_id_to_hex, identity_displayed, nonempty,
    reject_repeated_identities, render_disks,
};
#[cfg(test)]
use sources::unique_ids_wmi;
use sources::{PhysicalDiskIds, logical_drives, physical_disk_ids_wmi, unique_ids_powershell};

struct DiskInfo {
    device_id: String,
    model: String,
    serial: String,
    nvme_ids: Vec<(&'static str, String)>,
    firmware: String,
    hardware_id: Option<(String, bool)>,
    volumes: Vec<(String, String, Option<String>)>,
    details: Vec<(String, String, bool)>,
    failures: Vec<String>,
}

/// Collects this hardware section through the shared output builder.
pub fn collect(ctx: &Ctx, out: &mut Out) -> Result<(), win::Error> {
    let rows = wmi::query(
        Namespace::Cimv2,
        "SELECT DeviceID, Model, SerialNumber, FirmwareRevision, Index, PNPDeviceID FROM Win32_DiskDrive",
    )?;
    out.source("WMI (Win32_DiskDrive)");
    if rows.is_empty() {
        // C# parity: Hardware/DiskDriveInfo.cs:42. The empty body has no final CRLF.
        out.text("No disk drives detected.").trim_end();
        return Ok(());
    }
    let row_indices = proven_disk_indices(
        &rows
            .iter()
            .map(|row| (row.str("Index"), row.str("DeviceID")))
            .collect::<Vec<_>>(),
    );
    let indices: Vec<_> = row_indices.iter().copied().flatten().collect();
    // Native disk queries do not depend on volume, WMI identity or SetupAPI
    // snapshots. Start them while those independent sources are collected.
    let native_queries = std::thread::Builder::new()
        .name("disk queries".into())
        .spawn(move || storage::physical_queries(&indices));
    let mut sources = vec!["WMI (Win32_DiskDrive)"];
    let mut failures = Vec::new();
    let volumes = logical_drives(out, &mut sources, &mut failures);
    let unique_ids = match first_ok(
        out,
        "MSFT_PhysicalDisk",
        &[
            ("WMI (Storage)", &|| {
                physical_disk_ids_wmi().map(|m| (m, "WMI (Storage)"))
            }),
            ("PowerShell (Get-PhysicalDisk)", &|| {
                unique_ids_powershell().map(|unique_ids| {
                    (
                        PhysicalDiskIds {
                            unique_ids,
                            ..PhysicalDiskIds::default()
                        },
                        "PowerShell (Get-PhysicalDisk)",
                    )
                })
            }),
        ],
    ) {
        Ok((ids, source)) => {
            sources.push(source);
            ids
        }
        Err(error) => {
            failures.push(format!("UniqueId (WMI): {error}"));
            PhysicalDiskIds::default()
        }
    };
    let hardware_ids = ctx.hardware_ids();
    match &hardware_ids {
        Ok(_) => sources.push("SetupAPI (Ctx)"),
        Err(error) => {
            out.fallback_failed("SetupAPI hardware IDs", error);
        }
    }
    let mut disks = Vec::new();
    // Native work completes independently; consume results in the original WMI
    // order so rendering, identity precedence and source/failure order stay intact.
    let queries = match native_queries {
        Ok(worker) => worker.join().unwrap_or_else(|_| {
            out.fallback_failed(
                "native disk jobs",
                &Error::msg("storage worker", "disk jobs panicked"),
            );
            Vec::new()
        }),
        Err(error) => {
            out.fallback_failed(
                "native disk jobs",
                &Error::msg("storage worker", format!("start worker: {error}")),
            );
            Vec::new()
        }
    };
    let mut queries = queries.into_iter();
    for (row, index) in rows.into_iter().zip(row_indices) {
        // C# parity: Hardware/DiskDriveInfo.cs:134-138. Null differs from empty;
        // OEM placeholders and whitespace-trimmed empty strings are preserved.
        let device_id = row
            .str("DeviceID")
            .unwrap_or_else(|| "Unknown Device".into());
        let value = |name, default: &str| {
            row.str(name)
                .map(|v| trim_net(&v).to_owned())
                .unwrap_or_else(|| default.to_owned())
        };
        let mut disk = DiskInfo {
            volumes: volumes
                .iter()
                .filter(|v| v.physical == device_id)
                .map(|v| (v.letter.clone(), v.serial.clone(), v.ntfs_serial.clone()))
                .collect(),
            hardware_id: match &hardware_ids {
                Ok(ids) => row
                    .str("PNPDeviceID")
                    .and_then(|p| ids.get(&p.to_uppercase()).cloned())
                    .filter(|id| !id.is_empty())
                    .map(|id| (id, true)),
                Err(error) => Some((error.to_string(), false)),
            },
            device_id,
            model: value("Model", "Unknown Model"),
            serial: value("SerialNumber", "Unknown Serial"),
            nvme_ids: Vec::new(),
            firmware: value("FirmwareRevision", ""),
            details: Vec::new(),
            failures: Vec::new(),
        };
        // C# parity: Hardware/DiskDriveInfo.cs:140-144 (signed Int32 index).
        if let Some(index) = index {
            let storage::PhysicalQueries {
                nvme,
                ata,
                identifiers,
                layout,
            } = queries
                .next()
                .unwrap_or_else(storage::PhysicalQueries::unavailable);
            let mut storage_descriptors = Vec::new();
            let mut namespace_descriptor_ids = Vec::new();
            match nvme {
                Ok(identity) => {
                    match identity.controller_serial {
                        storage::IdentifyOutcome::Ok(serial) => {
                            disk.nvme_ids.push(("NVMe Controller Serial", serial))
                        }
                        storage::IdentifyOutcome::Empty => disk
                            .failures
                            .push("    NVMe Identify Controller: Empty serial".into()),
                        storage::IdentifyOutcome::NotAttempted { bus } => {
                            debug_assert_ne!(
                                bus,
                                windows::Win32::Storage::FileSystem::BusTypeNvme.0 as u32
                            );
                            if let Some(ata) = ata {
                                collect_ata(ata, out, &mut disk, &mut sources);
                            }
                        }
                        storage::IdentifyOutcome::Failed(error) => {
                            out.fallback_failed(
                                &format!("{} NVMe Controller Serial", disk.device_id),
                                &error,
                            );
                            disk.failures.push(format!(
                                "    NVMe Identify Controller: Unavailable ({error})"
                            ));
                        }
                    }
                    match identity.namespace {
                        storage::IdentifyOutcome::Ok(namespace) => {
                            if let Some(eui64) = namespace.eui64 {
                                disk.nvme_ids.push(("NVMe Namespace EUI-64", eui64));
                            }
                            if let Some(nguid) = namespace.nguid {
                                disk.nvme_ids.push(("NVMe Namespace NGUID", nguid));
                            }
                        }
                        storage::IdentifyOutcome::Empty
                        | storage::IdentifyOutcome::NotAttempted { .. } => {}
                        storage::IdentifyOutcome::Failed(error) => {
                            out.fallback_failed(
                                &format!("{} NVMe Namespace", disk.device_id),
                                &error,
                            );
                            disk.failures.push(format!(
                                "    NVMe Identify Namespace: Unavailable ({error})"
                            ));
                        }
                    }
                    match identity.namespace_descriptors {
                        storage::IdentifyOutcome::Ok(ids) => {
                            // CNS 0 keeps priority; CNS 3 only supplies absent fields.
                            for (label, value) in [
                                ("NVMe Namespace EUI-64", ids.eui64),
                                ("NVMe Namespace NGUID", ids.nguid),
                                ("NVMe Namespace UUID", ids.uuid),
                            ] {
                                if let Some(value) = value
                                    && !disk.nvme_ids.iter().any(|(old, _)| *old == label)
                                {
                                    namespace_descriptor_ids.push((label, value));
                                }
                            }
                        }
                        storage::IdentifyOutcome::Empty
                        | storage::IdentifyOutcome::NotAttempted { .. } => {}
                        storage::IdentifyOutcome::Failed(error) => {
                            out.fallback_failed(
                                &format!("{} NVMe Namespace Descriptor List", disk.device_id),
                                &error,
                            );
                            disk.failures.push(format!(
                                "    NVMe Namespace Descriptor List: Unavailable ({error})"
                            ));
                        }
                    }
                    if !disk.nvme_ids.is_empty() {
                        sources.push("native (NVMe Identify)");
                    }
                }
                // A failed bus probe cannot establish NVMe; keep it diagnostic-only.
                Err(error) => {
                    out.fallback_failed(&format!("{} NVMe Identify", disk.device_id), &error);
                }
            }
            if let Some(serial) = unique_ids.adapter_serials.get(&index)
                && serial.matches_disk(&disk.serial)
            {
                disk.details
                    .push(("Adapter Serial".into(), serial.value.clone(), true));
            }
            match identifiers {
                Ok(ids) => {
                    sources.push("native (storage)");
                    if let Some(id) = ids.selected
                        && !id.hex.is_empty()
                    {
                        disk.details.push(("UniqueId (IOCTL)".into(), id.hex, true));
                        disk.details.push((
                            "UniqueId (IOCTL) decoded".into(),
                            nonempty(&id.decoded).into(),
                            !id.decoded.is_empty(),
                        ));
                    }
                    match ids.descriptors {
                        storage::IdentifyOutcome::Ok(ids) => storage_descriptors = ids,
                        storage::IdentifyOutcome::Failed(error) => {
                            out.fallback_failed(
                                &format!("{} Storage Identifiers", disk.device_id),
                                &error,
                            );
                            disk.failures
                                .push(format!("    Storage Identifiers: Unavailable ({error})"));
                        }
                        storage::IdentifyOutcome::Empty
                        | storage::IdentifyOutcome::NotAttempted { .. } => {}
                    }
                }
                Err(error) => disk_error(out, &mut disk, "UniqueId (IOCTL)", &error),
            }
            if let Some(id) = unique_ids.unique_ids.get(&index) {
                disk.details
                    .push(("UniqueId (WMI)".into(), convert_unique_id_to_hex(id), true));
                disk.details.push((
                    "UniqueId (WMI) decoded".into(),
                    nonempty(id).into(),
                    !id.is_empty(),
                ));
            }
            match layout {
                Ok(Some(layout)) => {
                    sources.push("native (storage)");
                    let label = if layout.is_gpt {
                        "Partition Style: GPT | Disk GUID"
                    } else {
                        "Partition Style: MBR | Disk Signature"
                    };
                    disk.details.push((label.into(), layout.disk_id, true));
                    for guid in layout.partition_guids {
                        disk.details.push(("  Partition GUID".into(), guid, true));
                    }
                }
                Ok(None) => {
                    sources.push("native (storage)");
                }
                Err(error) => disk_error(out, &mut disk, "Partition Style", &error),
            }
            // Compare against every existing identity before adding descriptor lines.
            for (label, value) in namespace_descriptor_ids {
                if !identity_displayed(&disk, &value) {
                    disk.nvme_ids.push((label, value));
                    sources.push("native (NVMe Identify)");
                }
            }
            add_storage_identifiers(out, &mut disk, &storage_descriptors);
        } else {
            disk_error(
                out,
                &mut disk,
                "Disk Index",
                &Error::msg(
                    "Win32_DiskDrive Index",
                    "missing or invalid disk index; storage identities unavailable",
                ),
            );
        }
        disks.push(disk);
    }
    reject_repeated_identities(out, &mut disks);
    render_disks(out, &disks);
    for failure in failures {
        out.text(&failure);
    }
    // Out stores a single source string, so retain every successful source here.
    let mut distinct = Vec::new();
    for source in sources {
        if !distinct.contains(&source) {
            distinct.push(source);
        }
    }
    out.source(&distinct.join("; "));
    Ok(())
}

fn proven_disk_indices(rows: &[(Option<String>, Option<String>)]) -> Vec<Option<u32>> {
    if rows.len() > storage::MAX_DISKS {
        win::record(Error::msg(
            "Win32 disk index join",
            "implausible: disk count exceeds collection cap",
        ));
        return vec![None; rows.len()];
    }
    let parsed: Vec<_> = rows
        .iter()
        .map(|(index, device)| {
            index
                .as_deref()
                .and_then(|s| trim_net(s).parse::<i32>().ok())
                .filter(|&n| n >= 0)
                .map(|n| n as u32)
                .filter(|n| {
                    device
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(&format!(r"\\.\PHYSICALDRIVE{n}")))
                })
        })
        .collect();
    let mut counts = std::collections::HashMap::new();
    for index in parsed.iter().flatten() {
        *counts.entry(*index).or_insert(0usize) += 1;
    }
    parsed
        .into_iter()
        .map(|index| {
            if index.is_some_and(|n| counts.get(&n) == Some(&1)) {
                index
            } else {
                win::record(Error::msg(
                    "Win32 disk index join",
                    "ambiguous: invalid path/index or duplicate disk index",
                ));
                None
            }
        })
        .collect()
}

/// Win32 codes a healthy disk returns when it lacks a feature or has no media:
/// invalid function, not ready, not supported, no media in drive.
const EXPECTED_UNSUPPORTED: [u32; 4] = [1, 21, 50, 1112];

fn collect_ata(
    result: win::Result<storage::AtaIdentity>,
    out: &mut Out,
    disk: &mut DiskInfo,
    sources: &mut Vec<&str>,
) {
    let identity = match result {
        Ok(identity) => identity,
        Err(error) => {
            out.fallback_failed(&format!("{} ATA Identify", disk.device_id), &error);
            disk.failures
                .push(format!("    ATA Identify: Unavailable ({error})"));
            return;
        }
    };
    let wwn = match identity.wwn {
        storage::IdentifyOutcome::Ok(wwn) => storage::IdentifyOutcome::Ok(format!("{wwn:016X}")),
        storage::IdentifyOutcome::Failed(error) => storage::IdentifyOutcome::Failed(error),
        storage::IdentifyOutcome::Empty => storage::IdentifyOutcome::Empty,
        storage::IdentifyOutcome::NotAttempted { bus } => {
            storage::IdentifyOutcome::NotAttempted { bus }
        }
    };
    for (label, value, identifier) in [
        ("ATA Serial (Identify)", identity.serial, true),
        ("ATA Model (Identify)", identity.model, false),
        ("ATA Firmware (Identify)", identity.firmware, false),
        ("ATA WWN", wwn, true),
    ] {
        match value {
            storage::IdentifyOutcome::Ok(value) => {
                disk.details.push((label.into(), value, identifier));
                sources.push("native (ATA Identify)");
            }
            storage::IdentifyOutcome::Failed(error) => {
                out.fallback_failed(&format!("{} {label}", disk.device_id), &error);
                disk.failures
                    .push(format!("    {label}: Unavailable ({error})"));
            }
            storage::IdentifyOutcome::Empty if identifier && label == "ATA Serial (Identify)" => {
                disk.failures
                    .push("    ATA Identify Serial: Empty or placeholder serial".into());
            }
            storage::IdentifyOutcome::Empty | storage::IdentifyOutcome::NotAttempted { .. } => {}
        }
    }
}

fn disk_error(out: &mut Out, disk: &mut DiskInfo, label: &str, error: &Error) {
    out.fallback_failed(&format!("{} {label}", disk.device_id), error);
    // C# parity: Hardware/DiskDriveInfo.cs shows nothing when a disk does not
    // support a query; keep that case in `.diag.txt` only.
    // USB bridges (USBSTOR) reject the unique-ID property with ERROR_INVALID_PARAMETER.
    let unsupported_id = label == "UniqueId (IOCTL)" && error.code == 87;
    if !EXPECTED_UNSUPPORTED.contains(&error.code) && !unsupported_id {
        disk.failures.push(format!("    {label}: {error}"));
    }
}
