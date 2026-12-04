# realtek-usb-flasher provenance

This is this project's own tool, not a mirror of a third-party download. It was built by this project for the [MAC guide](../mac-spoofing.md#realtek-rtl8159-10gbe-lekuo-dr59r11-recommended).

- Name: `realtek-usb-flasher.exe`, window title "Realtek USB Flasher"
- Version: 1.1.0 (public build, contains no data from any specific adapter; the self-test uses synthetic images). Version 1.1.0 adds the RTL8156BG; 1.0.1 covered the RTL8159 only.
- Platform: Windows x64. The executable requests administrator rights.
- Purpose: read, back up, and change the stored MAC and the USB serial of a Realtek USB network adapter, through the Windows network driver's own control link. Nothing else on the chip is touched.
- Supported for writes:
  - Realtek RTL8159 USB 10GbE: USB ID `0BDA:815A`, chip ID `0x2020`. Verified on the Lekuo DR59R11.
  - Realtek RTL8156BG USB 2.5GbE: USB ID `0BDA:8156`, internal revision B. Verified with this project's reference scripts on one adapter ([RTL8156BG section](../mac-spoofing.md#realtek-rtl8156bg-25gbe)); a write by the app itself on this chip is not yet tested.
- Read-only: other RTL8156B variants (RTL8156BGH and others), RTL8156 and RTL8156A. The tool shows them but does not write. It lists no other adapters and refuses a chip whose ID does not match.

## Embedded files

None. The executable is a single file with no vendor files and no dependencies. It uses the Windows built-in Realtek driver or the Realtek driver from the Lekuo download.

At run time the tool writes one backup file per adapter to the `backups` folder next to the exe (`backups\<factory MAC>.rtl8159.json` or `backups\<factory MAC>.rtl8156b.json`). It holds the first full read, the latest read, and an append-only history of reads and changes.

## Integrity


| File | Bytes | SHA-256 |
|---|---:|---|
| `realtek-usb-flasher.exe` | 10,394,624 | `0571003889a3d209bef5f3600db2d4e1d2a2e76090026834f69b313eadbdf57d` |
