# Offline Tax Doc Redactor

A desktop app for Windows and Mac that hides personal data in tax PDFs before they go to an AI tool. Everything runs on the computer: the detection model is inside the app and no document leaves the machine.

## Using it

1. Add all of one client's PDFs together. A name found in one file is hidden in every other.
2. Look through the pages. Yellow is what will be hidden. Click a mark to keep it, drag a box to hide something else, or type a name to hide it everywhere.
3. Pages marked **Check** could not be read with confidence (scans, unreadable fonts, or a form with an expected box missing). Saving is blocked until you confirm each one.
4. Save. Each file becomes a PDF and a text version, with labels such as `[PERSON_1]`. Output names are neutral because original file names often contain client names.
5. Paste the AI tool's answer into **Restore names** to turn labels back into real values.

Always review before sharing. Detection is good, not perfect.

## What it looks for

Names, companies, SSNs, EINs, SINs, Canadian business numbers, addresses, emails, phones, bank and account numbers, birth dates and other IDs. Amounts, account codes, states, provinces and ordinary dates stay visible.

## Supported files

| | Type | Notes |
|---|---|---|
| Input | PDF (`.pdf`) | Must contain real text. Password-protected files work once you enter the password. Scanned pages open but are not read (no OCR), so they are flagged for you to check. |
| Output | PDF (`.pdf`) and text (`.txt`) | One of each per input file. |

Word, Excel, CSV and image files are not supported. Save or print them to PDF first; a photo or scan saved as a PDF still can't be read.

## Supported forms and versions

Tested on the official blank forms, filled with invented people, as fillable files and as flattened printouts. "2024 and newer" means every edition published since tax year 2024, or the one still in force where the form isn't reissued each year.

**United States**

| | Forms | Versions tested |
|---|---|---|
| Individual | 1040 | 2021, 2022, 2024 and newer |
| | 1040 Schedules C, E, F, SE | 2024 and newer |
| Corporation | 1120, 1120-S, 1120-F, 1120-H, 1120-X, Schedules D, G, K-2, K-3, M-3, PH | 2024 and newer |
| Partnership | 1065, 1065-X, Schedules B-1, D, K-2, K-3 | 2024 and newer |
| Estate, trust, nonprofit | 1041, 990, 990-EZ, 990-T, 4720, 5500-EZ | 2024 and newer |
| Schedule K-1 | 1065, 1120-S, 1041 | 2024 and newer |
| Attached to returns | 461, 851, 982, 1122, 1125-A, 1125-E, 2220, 3800, 4136, 4255, 4562, 4797, 5884, 6252, 6765, 7203, 8082, 8283, 8308, 8586, 8594, 8824, 8825, 8846, 8886, 8918, 8938, 8941, 8949, 8974, 8990, 8995, 8995-A | 2024 and newer |
| International | 1042, 1042-S, 5471, 5472, 8858, 8865 | 2024 and newer |
| Elections and extensions | 1128, 1138, 1139, 2553, 3115, 4466, 4868, 7004, 8050, 8716, 8809, 8822-B, 8832, SS-4 | 2024 and newer |
| Payroll and excise | 720, 940, 941, 941-X, 943, 944, 945, 2290, W-2, W-2G, W-3, W-4, W-9, 1094-B, 1094-C, 1095-B, 1095-C | 2024 and newer |
| Information returns | 1096, 1098, 1098-F, 1099-B, C, DA, DIV, G, INT, K, MISC, NEC, OID, R, S, 3921, 5498 | 2024 and newer |
| Signing and authority | 2848, 8453-PE, 8655, 8821, 8879, 8879-CORP, 8879-PE, 8879-S, 8879-F | 2024 and newer |

**Canada**

| | Forms | Versions tested |
|---|---|---|
| Individual | T1 (Ontario), TD1, T2200 | 2024 and newer (T1: 2025) |
| Corporation | T2, T2 Short, T2 Schedules 1 to 8, 24, 25, 28, 31, 49, 50, 53, 54, 55, 88, 100, 125, 141, T183CORP | 2024 and newer, or the edition in force |
| Business and property income | T2125, T2042, T776 | 2024 and newer |
| Partnership, trust, nonprofit | T5013 slip, summary and financial return, T3 return and slip, T1044, T3010 | 2024 and newer, or the edition in force |
| Slips and summaries | T4, T4A, T4A-NR, T5, T5008, T5018, NR4 | 2024 and newer |
| Elections and foreign reporting | T106, T1134, T1135, T2054, T2057, T2058, T2059, T2183, RC4649 | Edition in force |
| Other | AUT-01, GST190, RC1, T183, T661 | 2024 and newer |

Forms are recognised by their printed wording, not by year, so other years often work but have not been tested. Only the pages that hold names and numbers were filled in. Tax software can print its own layouts, so always review.

Not tested: US state returns, Quebec returns and slips (CO-17, RL-1), and the GST/HST return.

Any other PDF, such as a trial balance, general ledger, bank statement or letter, goes through the general rules and the model. So does Quebec's RL-1, which is not recognised as a form.

## How the output is made safe

Nothing is copied from the source PDF. Each page is drawn to an image with the boxes burned in, and a new text layer is written with only the words that were kept. Metadata, attachments, comments and hidden text therefore can't carry over. The finished file is then read back, and nothing is saved if a hidden value can still be found.

The label key is encrypted (AES-256-GCM), with its secret in Windows Credential Manager or the macOS Keychain.

## Building

Needs Rust, Node 22 and Yarn, plus the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
yarn
yarn assets   # downloads the model (about 950 MB) and PDFium, checksum-verified
yarn dev      # run it
yarn build    # make an installer for this computer
```

`.github/workflows/build.yml` builds both installers: run **Build installers** from the Actions tab. Windows is x64. Mac is Apple Silicon only, because ONNX Runtime no longer ships Intel Mac builds.

Installers are unsigned until you add certificates, so Windows SmartScreen and macOS Gatekeeper will warn. The Mac hardened runtime is off because an app without a team ID can't load its bundled PDFium with it on. When you add an Apple certificate, set `hardenedRuntime` to `true` (notarization requires it), sign `libpdfium.dylib` with the same certificate, and update the flag check in `build.yml`. See Tauri's guides for [Windows](https://v2.tauri.app/distribute/sign/windows/) and [macOS](https://v2.tauri.app/distribute/sign/macos/) signing.

## Measuring accuracy

Put PDFs in a folder, each with an `x.truth.json` beside it: `{"hide": ["John Smith"], "keep": ["45,210.33"]}`.

```sh
cargo run --release -p redact-cli -- eval path/to/folder
```

`tests/make_*.py` generate invented examples from blank IRS forms (`pip install pypdf reportlab pillow pypdfium2`). `tests/make_2025.py` and `tests/make_1040_years.py` build the sets behind the table above and only need `pip install pypdf cryptography` `tests/autofill.py` fills every blank in a folder by reading its box labels, which is how the business forms are tested; `cryptography` and `pypdfium2` are needed too. Each script says where its blank forms come from or takes the folder they are in.

## Layout

- `crates/core`: PDF reading, rules (`rules.rs`, `forms.rs`, `captions.rs`, `classify.rs`), model, linking names (`resolve.rs`), export, vault
- `crates/cli`: command line for testing
- `src-tauri`, `ui`: the desktop app

## License

[GNU Affero General Public License v3.0](LICENSE). Firms can use it and change it for their own work, client work included, without publishing their changes. Anyone who passes on a copy, modified or not, has to make its source available under the same license. Anyone who lets people use a modified version over a network has to offer those users its source too. Bundled components keep their own licenses: see [THIRD_PARTY.md](THIRD_PARTY.md).

Contributions are welcome as pull requests, and are accepted under the same license. Never include real client documents; use invented examples.
