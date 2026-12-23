// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later
use std::{
    env,
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const ASSETS: [&str; 13] = [
    "index.html",
    "app.js",
    "app.css",
    "theme.js",
    "favicon.svg",
    "squid-smoke.png",
    "paper-shaders-license.txt",
    "fonts/InstrumentSans-OFL.txt",
    "fonts/JetBrainsMono-OFL.txt",
    "fonts/instrument-sans-latin-wght-normal.woff2",
    "fonts/instrument-sans-latin-ext-wght-normal.woff2",
    "fonts/jetbrains-mono-latin-wght-normal.woff2",
    "fonts/jetbrains-mono-latin-ext-wght-normal.woff2",
];
const GZIP_ASSETS: [&str; 2] = ["app.js.gz", "app.css.gz"];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-env-changed=CCP_PANEL_DIST");
    for path in [
        "../../getting-started",
        "web/src",
        "web/public",
        "web/index.html",
        "web/package.json",
        "web/package-lock.json",
        "web/vite.config.ts",
        "web/tsconfig.json",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let output = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("missing Cargo output directory"))?,
    )
    .join("panel");
    if let Some(input) = env::var_os("CCP_PANEL_DIST") {
        let input = PathBuf::from(input);
        println!("cargo:rerun-if-changed={}", input.display());
        copy_assets(&input, &output)?;
    } else {
        let web = PathBuf::from(
            env::var_os("CARGO_MANIFEST_DIR")
                .ok_or_else(|| io::Error::other("missing manifest directory"))?,
        )
        .join("web");
        if !web.join("node_modules").is_dir() {
            return Err(io::Error::other("frontend dependencies missing: install Node24 and run npm ci --prefix crates/server/web --ignore-scripts before building the server").into());
        }
        let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let status = Command::new(npm)
            .current_dir(web)
            .args(["run", "build", "--", "--emptyOutDir", "--outDir"])
            .arg(&output)
            .status()?;
        if !status.success() {
            return Err(io::Error::other("frontend build failed").into());
        }
    }
    for asset in ASSETS.into_iter().chain(GZIP_ASSETS) {
        if !fs::symlink_metadata(output.join(asset))?.is_file() {
            return Err(io::Error::other("frontend asset must be a regular file").into());
        }
    }
    Ok(())
}
fn copy_assets(input: &Path, output: &Path) -> io::Result<()> {
    for asset in ASSETS.into_iter().chain(GZIP_ASSETS) {
        let source = input.join(asset);
        let destination = output.join(asset);
        let optional = GZIP_ASSETS.contains(&asset);
        let metadata = match fs::symlink_metadata(&source) {
            Err(error) if optional && error.kind() == io::ErrorKind::NotFound => {
                // Older prebuilds only contain plain assets. Clear any stale
                // sidecar in Cargo's reused output directory for include_bytes!.
                fs::write(destination, [])?;
                continue;
            }
            result => result?,
        };
        if !metadata.is_file() {
            return Err(io::Error::other(
                "prebuilt frontend asset must be a regular file",
            ));
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, destination)?;
    }
    Ok(())
}
