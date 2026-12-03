//! `cargo xtask web --app <example> --release --split`: the app's pages as lazy chunks.
//!
//! The app marks its split points with Dioxus's wasm-split (`wasm_split::lazy_loader!`, behind
//! its `split` feature: the LAM ASM example's `src/split.rs`). The build links the module with
//! its relocations (`--emit-relocs`) and has wasm-bindgen keep the function names and lld's
//! exports; the splitter (`wasm_split_cli::Splitter`) then reads both modules, follows the call
//! graph from each split point, and writes:
//!
//! - the main module over `<name>_bg.wasm`: what the app's start reaches, with a table slot
//!   for each split point that a stub calls through;
//! - a module per split point, `<name>.<split>.wasm`: what only that point reaches, which on
//!   load fills its slots in the main module's table and its data into the shared memory;
//! - the shared chunks a module needs, `<name>.chunk-<n>.wasm` (none with this version: its
//!   chunking leaves code that two split points share in both);
//! - their loader, `<name>.split.js`, which wasm-bindgen's `<name>.js` imports: each split
//!   point's `load` import fetches and instantiates its module the first time the app asks.
//!
//! Each output goes through `wasm-opt -O1` (which also packs the main module's memory, so the
//! data the split modules took away leaves it). A copy that keeps the function names is left
//! in `target/wasm32-unknown-unknown/wasm-release/<name>-split/` for `tools/wasm-size.mjs`,
//! with the modules as the splitter wrote them (`*.unopt.wasm`).
//!
//! Adapted from dioxus-cli 0.7.10 (`src/build/web.rs`, `BuildRequest::bundle_web`: how the
//! splitter is run and its loader written) and wasm-split-cli 0.7.10 (`src/__wasm_split.js`,
//! `makeLoad`), Copyright Dioxus Labs, MIT OR Apache-2.0.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

/// Splits the module wasm-bindgen wrote into `dist` as `<name>_bg.wasm` at its split points,
/// with `original`, cargo's module (relocations and all), for the call graph.
pub fn split(original: &Path, dist: &Path, name: &str) -> Result<()> {
    let main_path = dist.join(format!("{name}_bg.wasm"));
    let original_bytes = fs::read(original).context("cargo's module")?;
    let bindgened = fs::read(&main_path).context("wasm-bindgen's module")?;
    let modules = wasm_split_cli::Splitter::new(&original_bytes, &bindgened)
        .context("the splitter could not read the modules (built with --emit-relocs?)")?
        .emit()
        .context("the splitter could not write the split modules")?;
    if modules.modules.is_empty() {
        bail!("{name} has no split points (is the app's `split` feature on?)");
    }

    let analysis = original.with_file_name(format!("{name}-split"));
    fs::create_dir_all(&analysis)?;
    let mut glue = String::new();
    // The shared chunks, those a module needs only.
    let needed: std::collections::BTreeSet<usize> = modules
        .modules
        .iter()
        .flat_map(|module| module.relies_on_chunks.iter().copied())
        .collect();
    for idx in &needed {
        let file = format!("{name}.chunk-{idx}.wasm");
        write_optimized(&modules.chunks[*idx].bytes, &dist.join(&file), &analysis)?;
        writeln!(
            glue,
            "const chunk{idx} = makeLoad(new URL('./{file}', import.meta.url), []);"
        )?;
    }
    let mut files = Vec::new();
    for module in &modules.modules {
        let (Some(hash), Some(function)) = (&module.hash_id, &module.component_name) else {
            bail!("the splitter wrote a module without its split point's name");
        };
        let file = format!("{name}.{}.wasm", module.module_name);
        if files.contains(&file) {
            bail!(
                "two split points name the module {:?}: each needs its own",
                module.module_name
            );
        }
        write_optimized(&module.bytes, &dist.join(&file), &analysis)?;
        let deps: Vec<String> = module
            .relies_on_chunks
            .iter()
            .map(|idx| format!("chunk{idx}"))
            .collect();
        writeln!(
            glue,
            "export const __wasm_split_load_{}_{hash}_{function} = makeLoad(new URL('./{file}', import.meta.url), [{}]);",
            module.module_name,
            deps.join(", ")
        )?;
        files.push(file);
    }
    write_optimized(&modules.main.bytes, &main_path, &analysis)?;

    // The loader, and wasm-bindgen's script importing it under its own name (the import's
    // module in the wasm stays `./__wasm_split.js`; only the script's path changes, so the
    // two modules of an app each have theirs).
    let loader = format!("{name}.split.js");
    fs::write(
        dist.join(&loader),
        LOADER.replace("{{MODULE}}", name) + &glue,
    )?;
    let script = dist.join(format!("{name}.js"));
    let js = fs::read_to_string(&script)?;
    let mut rewritten = js.clone();
    for quote in ['\'', '"'] {
        rewritten = rewritten.replace(
            &format!("from {quote}./__wasm_split.js{quote}"),
            &format!("from {quote}./{loader}{quote}"),
        );
    }
    if rewritten == js {
        bail!("wasm-bindgen's {name}.js does not import ./__wasm_split.js");
    }
    fs::write(&script, rewritten)?;

    let size = |file: &str| -> Result<String> {
        Ok(format!(
            "{:.0} KB",
            fs::metadata(dist.join(file))?.len() as f64 / 1024.
        ))
    };
    println!(
        "split {name}: the main module {}; {}",
        size(&format!("{name}_bg.wasm"))?,
        files
            .iter()
            .map(|file| Ok(format!("{file} {}", size(file)?)))
            .collect::<Result<Vec<_>>>()?
            .join(", ")
    );
    Ok(())
}

/// Writes one of the splitter's modules to `path` through `wasm-opt -O1`, and into
/// `analysis` as the splitter wrote it (`*.unopt.wasm`) and optimized with its names kept.
fn write_optimized(bytes: &[u8], path: &Path, analysis: &Path) -> Result<()> {
    let file = path.file_name().context("a module's path")?;
    let named = analysis.join(file);
    let unoptimized = named.with_extension("unopt.wasm");
    fs::write(&unoptimized, bytes)?;
    match crate::web::wasm_opt() {
        Some(wasm_opt) => {
            crate::web::run_wasm_opt(&wasm_opt, &unoptimized, path, &[])?;
            crate::web::run_wasm_opt(&wasm_opt, &unoptimized, &named, &["-g"])?;
        }
        None => {
            fs::write(path, bytes)?;
            fs::write(&named, bytes)?;
        }
    }
    Ok(())
}

/// Removes what a split build of `name` wrote into `dist` beside wasm-bindgen's files: its
/// loader and its split modules (`<name>.<split>.wasm`; wasm-bindgen's is `<name>_bg.wasm`).
pub fn remove_outputs(dist: &Path, name: &str) -> Result<()> {
    let Ok(entries) = fs::read_dir(dist) else {
        return Ok(());
    };
    let prefix = format!("{name}.");
    for entry in entries {
        let entry = entry?;
        let file = entry.file_name();
        let Some(file) = file.to_str() else { continue };
        let ours = file == format!("{name}.split.js")
            || (file.starts_with(&prefix) && file.ends_with(".wasm"));
        if ours && entry.file_type()?.is_file() {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// The loader's code; the build appends one `makeLoad` a split module (and a shared chunk).
const LOADER: &str = r#"// The split modules of {{MODULE}} (cargo xtask web --split): each a part of the app
// the splitter moved out of the main module, fetched and instantiated the first time the
// app reaches it. wasm-bindgen's {{MODULE}}.js imports this file, and the main module calls
// each export below with a callback when its split point is first reached. Adapted from
// wasm-split-cli 0.7.10's __wasm_split.js (makeLoad), Copyright Dioxus Labs, MIT OR
// Apache-2.0. Unlike it, a module is fetched once however often it is asked for, and a
// failure (offline, say, before the page was ever opened) answers the app instead of
// leaving it waiting.
import {initSync} from './{{MODULE}}.js';

// The exports of the split modules loaded so far, which later ones may import.
const fused = {};

function makeLoad(url, deps) {
  let loading;
  const start = async (priority) => {
    const ready = await Promise.all(deps.map((dep) => dep()));
    if (!ready.every(Boolean)) return false;
    try {
      const response = await fetch(url, {priority});
      if (!response.ok) throw new Error(response.status + ' ' + response.statusText);
      // The main module's exports: its memory, table and globals, which the split
      // module imports, and every function it calls back into.
      const main = initSync(undefined);
      const shared = {};
      for (const name in main) shared[name] = main[name];
      Object.assign(shared, fused);
      const {instance} = await WebAssembly.instantiateStreaming(response, {
        env: {memory: main.memory},
        __wasm_split: shared,
      });
      Object.assign(fused, instance.exports);
      // When the part was in, for tools/web-load.mjs and the browser's own timeline.
      performance.mark('rustryx:part ' + String(url).split('/').pop());
      return true;
    } catch (error) {
      console.error('A part of the app could not load:', String(url), error);
      return false;
    }
  };
  // The app's background fetch of parts it has not opened yet asks for a low priority
  // (globalThis.rustryxPartPriority, set while it starts one), so it does not compete
  // with what the page loads for the visitor.
  const load = () => (loading ??= start(globalThis.rustryxPartPriority || 'auto'));
  // From the main module: a callback (an index in its table) and the data it takes, called
  // with whether the module is in. From another loader: no callback, and a promise.
  return (callback, data) => {
    const done = load();
    if (callback === undefined) return done;
    done.then((ok) => initSync(undefined).__indirect_function_table.get(callback)(data, ok));
  };
}

"#;
