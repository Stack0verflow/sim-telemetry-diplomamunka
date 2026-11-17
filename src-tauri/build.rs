#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::path::Path;
use std::{env, fs};

/**
 * Embeds the Common Controls v6 manifest into every executable artifact on
 * Windows. `tauri-build` normally embeds this dependency only into application
 * binaries, leaving unit-test harnesses on Common Controls v5. Those harnesses
 * then cannot resolve APIs used by Tauri's dialog and tray dependencies (for
 * example `TaskDialogIndirect`).
 */
fn embed_windows_app_manifest() {
    println!("cargo:rerun-if-changed=windows-app-manifest.rc");
    println!("cargo:rerun-if-changed=windows-app.exe.manifest");

    embed_resource::compile_for_everything("windows-app-manifest.rc", embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed the Windows application manifest");
}

/**
 * Ensures that the local AI staging directories exist.
 * Creates the necessary directories for CPU, Vulkan and library backends if
 * they do not already exist.
 *
 * These directories are Tauri resources on every platform. macOS does not use
 * the dynamic backend modules, but the resource paths must still exist while
 * Tauri validates the bundle configuration.
 */
fn ensure_local_ai_staging_directories() {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(std::path::PathBuf::from)
        .expect("CARGO_MANIFEST_DIR must be set");
    let staging_root = manifest_dir.join("target").join("local-ai-native");

    for directory in [
        staging_root.join("backends").join("cpu"),
        staging_root.join("backends").join("vulkan"),
        staging_root.join("libraries"),
    ] {
        fs::create_dir_all(directory).expect("failed to create local AI staging directory");
    }
}

/**
 * Stages the local AI libraries by copying the generated CPU and Vulkan backend
 * modules and required core libraries into their packaging directories.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn stage_local_ai_libraries() {
    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(std::path::PathBuf::from)
        .expect("CARGO_MANIFEST_DIR must be set");
    let staging_root = manifest_dir.join("target").join("local-ai-native");
    let cpu_dir = staging_root.join("backends").join("cpu");
    let vulkan_dir = staging_root.join("backends").join("vulkan");
    let libraries_dir = staging_root.join("libraries");

    for directory in [&cpu_dir, &vulkan_dir, &libraries_dir] {
        fs::create_dir_all(directory).expect("failed to create local AI staging directory");
        for entry in fs::read_dir(directory)
            .expect("failed to read local AI staging directory")
            .flatten()
        {
            if entry.path().is_file() {
                fs::remove_file(entry.path()).expect("failed to clear staged local AI library");
            }
        }
    }

    let backends_dir = env::var_os("DEP_LLAMA_BACKENDS_DIR")
        .map(std::path::PathBuf::from)
        .expect("llama.cpp did not expose its dynamic backend directory");

    for entry in fs::read_dir(&backends_dir)
        .expect("failed to read llama.cpp dynamic backend directory")
        .flatten()
    {
        let path = entry.path();
        if !path.is_file() || !is_dynamic_library_extension(&path) {
            continue;
        }

        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let destination = if file_name.contains("vulkan") {
            &vulkan_dir
        } else if file_name.contains("cpu") {
            &cpu_dir
        } else {
            continue;
        };
        copy_file(&path, &destination.join(path.file_name().unwrap()));
    }

    assert!(
        directory_contains_library(&cpu_dir),
        "llama.cpp did not produce a dynamic CPU backend"
    );

    let llama_out_dir = backends_dir
        .parent()
        .expect("llama.cpp backend directory must have a parent");
    copy_core_libraries(llama_out_dir, &libraries_dir);
    assert!(
        directory_contains_named_library(&libraries_dir, "ggml")
            && directory_contains_named_library(&libraries_dir, "llama"),
        "llama.cpp did not produce the required shared core libraries"
    );

    // instruct Cargo to rerun this build script if the backend directory changes
    println!("cargo:rerun-if-env-changed=DEP_LLAMA_BACKENDS_DIR");
}

/**
 * Copies the core libraries (ggml and llama) from the given root directory to the
 * destination directory. Ignores CPU and Vulkan specific backends.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn copy_core_libraries(root: &Path, destination: &Path) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if !is_dynamic_library_extension(&path) {
                continue;
            }
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if (file_name.contains("ggml") || file_name.contains("llama"))
                && !file_name.contains("ggml-cpu")
                && !file_name.contains("ggml-vulkan")
            {
                copy_file(&path, &destination.join(path.file_name().unwrap()));
            }
        }
    }
}

/**
 * Determines if the given path points to a dynamic library file,
 * e.g. `.dll` on Windows or `.so` on Linux.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn is_dynamic_library_extension(path: &Path) -> bool {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    file_name.ends_with(".dll") || file_name.ends_with(".so") || file_name.contains(".so.")
}

/**
 * Checks if the given directory contains any dynamic library files.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn directory_contains_library(directory: &Path) -> bool {
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().is_file() && is_dynamic_library_extension(&entry.path()))
        })
        .unwrap_or(false)
}

/**
 * Checks if the given directory contains a dynamic library file with the given name.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn directory_contains_named_library(directory: &Path, name: &str) -> bool {
    fs::read_dir(directory)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry.path().is_file()
                    && is_dynamic_library_extension(&entry.path())
                    && entry
                        .file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains(name)
            })
        })
        .unwrap_or(false)
}

/**
 * Copies a file from the source path to the destination path.
 */
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn copy_file(source: &Path, destination: &Path) {
    fs::copy(source, destination).unwrap_or_else(|error| {
        panic!(
            "failed to stage local AI library '{}' at '{}': {error}",
            source.display(),
            destination.display()
        )
    });
}

fn main() {
    embed_windows_app_manifest();
    ensure_local_ai_staging_directories();

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    stage_local_ai_libraries();

    let attributes = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    tauri_build::try_build(attributes).expect("failed to run the Tauri build script");
}
