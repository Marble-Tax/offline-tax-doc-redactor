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

Tested on the official blank forms, filled with invented people. Where a form has no 2025 edition, the one in force for 2025 was used.

| Form | Versions tested |
|---|---|
| 1040 | 2021, 2022, 2024, 2025 |
| 1040 Schedule C, 1120-S | 2025 |
| Schedule K-1 (1065, 1120-S, 1041) | 2025 |
| W-2 | 2025 |
| 1098, 1099-NEC, 1099-MISC | Rev. April 2025 |
| 1099-B, 1099-R | 2025 |
| 1099-INT, 1099-DIV | Rev. January 2024 |
| 1099-G, 1099-K | Rev. March 2024 |
| 8879 | Rev. January 2021, Rev. December 2026 |
| T1 (Ontario), T2, T3, T4, T4A, T5 | 2025 |
| T5013 | 2021 (current edition) |

Forms are recognised by their printed labels, not by year, so other years often work but have not been tested. Only the pages that hold names and numbers were filled in. Tax software can print its own layouts, so always review.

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

`tests/make_*.py` generate invented examples from blank IRS forms (`pip install pypdf reportlab pillow pypdfium2`). `tests/make_2025.py` and `tests/make_1040_years.py` build the sets behind the table above and only need `pip install pypdf cryptography`; each says where its blank forms come from.

## Layout

- `crates/core`: PDF reading, rules (`rules.rs`, `forms.rs`, `classify.rs`), model, linking names (`resolve.rs`), export, vault
- `crates/cli`: command line for testing
- `src-tauri`, `ui`: the desktop app
