// Downloads the detection model and PDFium into vendor/, checking every file
// against a pinned SHA-256. This is the only step that uses the network; the
// finished app carries these files with it.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync } from "node:fs";
import { copyFile, mkdir, rename, rm } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const vendor = join(dirname(fileURLToPath(import.meta.url)), "..", "vendor");
const MODEL = "https://huggingface.co/openai/privacy-filter/resolve/7ffa9a043d54d1be65afb281eddf0ffbe629385b/";
const files = [
  ["config.json", "config.json", "b2b26a4a4a000639ad30b0c264adbefe365bdb567fbd7bb27303b8c438375bd1"],
  ["tokenizer.json", "tokenizer.json", "0614fe83cadab421296e664e1f48f4261fa8fef6e03e63bb75c20f38e37d07d3"],
  ["onnx/model_q4.onnx", "model_q4.onnx", "8f7dee8b46d096f052b359375dfba5d983cc4d18c44a783bf548615c472f8dea"],
  ["onnx/model_q4.onnx_data", "model_q4.onnx_data", "f30998e28c71c5374cc7e8b7de8f0f83e981592c0c2d652d2ad4928454dbb496"],
];
const PYPI = "https://files.pythonhosted.org/packages/";
const pdfium = {
  "win32-x64": ["pdfium.dll", "27/50/73023b28115d518e2e6a5b8f55e597bc6f64302bedc0fb80abb90fbe2e1c/pypdfium2-5.16.1-py3-none-win_amd64.whl", "90e3484ee3eec10daddf2d1509e7d7bd06e845437b76941e870720633df13391"],
  "darwin-arm64": ["libpdfium.dylib", "e1/5c/ae116b98fd9368374dd43ee57257ac6c27f722ecea6ca10287642b60bec0/pypdfium2-5.16.1-py3-none-macosx_13_0_arm64.whl", "246cf71341f33834457aa06832d7814764848cbc8ebd3ca846931cb7c00215e9"],
  "linux-x64": ["libpdfium.so", "b9/53/cd274fdf1992f05bfd748f9b59748857367bb7782f4105ad18d867464b0d/pypdfium2-5.16.1-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl", "d0267f03985910f8e43e7b59047a8e89a26c64d842c7f30e3328f560edcb2f98"],
}[`${process.platform}-${process.arch}`];
if (!pdfium) throw new Error(`Unsupported platform: ${process.platform}-${process.arch} (Windows x64 and Apple Silicon Macs are supported)`);

async function sha256(path) {
  const hash = createHash("sha256");
  await pipeline(createReadStream(path), hash);
  return hash.digest("hex");
}

async function fetchFile(url, path, sum) {
  if (existsSync(path) && (await sha256(path)) === sum) return console.log("have", path);
  console.log("get ", url);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${res.status} ${url}`);
  const part = `${path}.part`;
  await pipeline(Readable.fromWeb(res.body), createWriteStream(part));
  const got = await sha256(part);
  if (got !== sum) {
    await rm(part);
    throw new Error(`Checksum mismatch for ${url}: ${got}`);
  }
  await rename(part, path);
}

await mkdir(join(vendor, "model"), { recursive: true });
await mkdir(join(vendor, "pdfium"), { recursive: true });
for (const [from, to, sum] of files) await fetchFile(MODEL + from, join(vendor, "model", to), sum);

const [lib, wheel, sum] = pdfium;
const tmp = join(vendor, "unpack");
await rm(tmp, { recursive: true, force: true });
await mkdir(tmp);
const zip = join(vendor, "pdfium.zip");
await fetchFile(PYPI + wheel, zip, sum);
// Windows and macOS ship a tar that reads zip files; Linux has unzip.
const windowsTar = join(process.env.SystemRoot ?? "", "System32", "tar.exe");
if (process.platform === "linux") execFileSync("unzip", ["-q", zip, "-d", tmp]);
else execFileSync(process.platform === "win32" ? windowsTar : "tar", ["-xf", zip, "-C", tmp]);
await copyFile(join(tmp, "pypdfium2_raw", lib), join(vendor, "pdfium", lib));
await rm(tmp, { recursive: true });
console.log("Assets are ready.");
