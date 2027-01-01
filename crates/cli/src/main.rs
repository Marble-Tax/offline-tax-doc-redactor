//! Command-line front end, mainly for measuring accuracy.
//!
//!   redact-cli export <out-dir> <file.pdf>...
//!   redact-cli list <file.pdf>...
//!   redact-cli text <file.pdf>...
//!   redact-cli eval <dir>
//!
//! `eval` reads `x.truth.json` beside each `x.pdf`:
//!   {"hide": ["John Smith", ...], "keep": ["45,210.33", ...]}
//! Options: --no-model, --assets <dir> (default: vendor)

use anyhow::{bail, Context, Result};
use redactor_core::export::Style;
use redactor_core::{model::Model, pdfium, Session};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn pdfium_path(assets: &Path) -> PathBuf {
    let name = if cfg!(windows) { "pdfium.dll" } else if cfg!(target_os = "macos") { "libpdfium.dylib" } else { "libpdfium.so" };
    assets.join("pdfium").join(name)
}

fn load(files: &[PathBuf], mut model: Option<&mut Model>) -> Result<Session> {
    let mut s = Session::default();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy();
        let doc = Session::read(&name, &std::fs::read(f)?, None, model.as_deref_mut(), &|_| {}).with_context(|| f.display().to_string())?;
        s.insert(doc);
    }
    Ok(s)
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Whole-word containment.
fn contains(hay: &str, needle: &str) -> bool {
    hay.match_indices(needle).any(|(i, _)| {
        let edge = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        edge(hay[..i].chars().last()) && edge(hay[i + needle.len()..].chars().next())
    })
}

/// Also finds a number printed one digit per box, or without its separators.
fn leaked(text: &str, value: &str) -> bool {
    let v = squash(value);
    let loose = |s: &str| s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>();
    let id = v.chars().filter(char::is_ascii_digit).count() >= 6 && v.chars().count() <= 20;
    contains(text, &v) || id && loose(text).contains(&loose(&v))
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let no_model = args.iter().position(|a| a == "--no-model").map(|i| args.remove(i)).is_some();
    let mut assets = PathBuf::from("vendor");
    if let Some(i) = args.iter().position(|a| a == "--assets") {
        args.remove(i);
        assets = args.remove(i).into();
    }
    if args.len() < 2 {
        bail!("usage: redact-cli export <out-dir> <pdf>... | list <pdf>... | text <pdf>... | eval <dir>  [--no-model] [--assets <dir>]");
    }
    pdfium::init(&pdfium_path(&assets))?;
    let mut model = if no_model || args[0] == "text" { None } else { Some(Model::load(&assets.join("model"))?) };
    let paths: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
    match args[0].as_str() {
        "list" => {
            let s = load(&paths, model.as_mut())?;
            for d in s.view().docs {
                for (i, p) in d.pages.iter().enumerate() {
                    println!("{} p{} {:?}", d.name, i + 1, p.flags);
                    if let Some(f) = &p.form {
                        let b: Vec<String> = f.boxes.iter().map(|b| format!("{}: {:?}", b.name, b.state)).collect();
                        println!("  form {} [{}]", f.form, b.join(", "));
                    }
                    for m in &p.marks {
                        println!("  {:<12} {:<11} {}", m.label, format!("{:?}", m.source), m.text);
                    }
                }
            }
        }
        "text" => {
            let s = load(&paths, None)?;
            s.docs.iter().flat_map(|d| &d.pages).for_each(|p| println!("{}\n-----", p.hay));
        }
        "export" => {
            let s = load(&paths[1..], model.as_mut())?;
            let (out, _) = s.export(&paths[0], Style::Labels, 0)?;
            out.files.iter().for_each(|f| println!("{}", f.display()));
        }
        "eval" => {
            let mut pdfs: Vec<PathBuf> = std::fs::read_dir(&paths[0])?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect();
            pdfs.sort();
            let (mut hid, mut want, mut stayed, mut keep, mut pages, t0) = (0, 0, 0, 0, 0, Instant::now());
            for f in pdfs {
                let truth = f.with_extension("truth.json");
                let Ok(t) = std::fs::read(&truth) else { continue };
                let t: serde_json::Value = serde_json::from_slice(&t)?;
                let mut s = load(std::slice::from_ref(&f), model.as_mut())?;
                for (d, p) in s.blockers() {
                    println!("{}: page {} flagged", f.display(), p + 1);
                    s.set_reviewed(d, p, true)?;
                }
                pages += s.docs[0].pages.len();
                let dir = std::env::temp_dir().join(format!("redact-eval-{}", std::process::id()));
                let out = s.export(&dir, Style::Labels, 0);
                let list = |k: &str| t[k].as_array().cloned().unwrap_or_default().into_iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>();
                let text = match &out {
                    Ok((o, _)) => squash(&std::fs::read_to_string(&o.files[1])?),
                    Err(e) => {
                        // Nothing usable came out, which is as bad as a miss.
                        println!("{}: NOT SAVED: {e:#}", f.file_name().unwrap().to_string_lossy());
                        want += list("hide").len();
                        keep += list("keep").len();
                        continue;
                    }
                };
                std::fs::remove_dir_all(&dir)?;
                let missed: Vec<String> = list("hide").into_iter().filter(|v| leaked(&text, v)).collect();
                let lost: Vec<String> = list("keep").into_iter().filter(|v| !contains(&text, &squash(v))).collect();
                want += list("hide").len();
                hid += list("hide").len() - missed.len();
                keep += list("keep").len();
                stayed += list("keep").len() - lost.len();
                println!("{}: missed {missed:?}  over-redacted {lost:?}", f.file_name().unwrap().to_string_lossy());
            }
            println!("\nhidden {hid}/{want}   kept {stayed}/{keep}   {pages} pages in {:.1?}", t0.elapsed());
            if want == 0 || hid < want {
                bail!("{} of {want} values were not hidden", want - hid);
            }
        }
        other => bail!("unknown command {other}"),
    }
    Ok(())
}
