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

Recognised forms, whose key boxes are each checked: W-2, 1040, Schedule C, 1120-S, K-1 (1065, 1120-S, 1041), 1098, 1099, 8879, T4, T4A, T3, T5, T5013, T1 and T2. Anything else, such as a trial balance, goes through the general rules and the model. Scans are not read (no OCR).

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

`tests/make_*.py` generate invented examples from blank IRS forms (`pip install pypdf reportlab pillow pypdfium2`).

## Layout

- `crates/core`: PDF reading, rules (`rules.rs`, `forms.rs`, `classify.rs`), model, linking names (`resolve.rs`), export, vault
- `crates/cli`: command line for testing
- `src-tauri`, `ui`: the desktop app
