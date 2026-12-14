use std::env;
use std::path::PathBuf;

fn main() {
    linker_be_nice();
    println!("cargo:rustc-link-arg=-Tdefmt.x");
    // make sure linkall.x is the last linker script (otherwise might cause problems with flip-link)
    println!("cargo:rustc-link-arg=-Tlinkall.x");
    lp_code();
    // Printing `rerun-if-changed` above turns off the default of running this
    // script again after any change in the package, so name this file, too.
    println!("cargo:rerun-if-changed=build.rs");
}

/// On a deep-sleep node, writes `$OUT_DIR/lp_code.rs`: the call of
/// `load_lp_code!` that embeds the coprocessor program. The xtask builds the
/// program before this firmware.
///
/// The macro takes the ELF's path only as a string literal, and reads it
/// relative to the compiler's working directory. Writing the call here gives
/// it the full path. The compiler doesn't notice when the ELF changes, so
/// `rerun-if-changed` does that.
fn lp_code() {
    if env::var_os("CARGO_FEATURE_DEEP_SLEEP").is_none() {
        return;
    }
    // The coprocessor's target; see `Chip::lp_target` in the xtask. The S3
    // line is S3 only; delete it together with S3 support.
    let target = if env::var_os("CARGO_FEATURE_ESP32S3").is_some() {
        "riscv32imc-unknown-none-elf"
    } else {
        "riscv32imac-unknown-none-elf"
    };
    // The workspace's target folder, like cargo picks it.
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("..").join("..").join("target"));
    let elf = target_dir.join(target).join("release").join("lp-tempsense");
    assert!(
        elf.exists(),
        "{} is missing: build the firmware with `cargo xtask build <node>`, which builds the \
         coprocessor program first",
        elf.display()
    );
    println!("cargo:rerun-if-changed={}", elf.display());

    let path = elf.to_str().expect("the target folder's path isn't UTF-8");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("lp_code.rs");
    std::fs::write(out, format!("esp_hal::load_lp_code!({path:?})\n")).unwrap();
}

fn linker_be_nice() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        let kind = &args[1];
        let what = &args[2];

        match kind.as_str() {
            "undefined-symbol" => match what.as_str() {
                what if what.starts_with("_defmt_") => {
                    eprintln!();
                    eprintln!(
                        "💡 `defmt` not found - make sure `defmt.x` is added as a linker script and you have included `use defmt_rtt as _;`"
                    );
                    eprintln!();
                }
                "_stack_start" => {
                    eprintln!();
                    eprintln!("💡 Is the linker script `linkall.x` missing?");
                    eprintln!();
                }
                what if what.starts_with("esp_rtos_") => {
                    eprintln!();
                    eprintln!(
                        "💡 `esp-radio` has no scheduler enabled. Make sure you have initialized `esp-rtos` or provided an external scheduler."
                    );
                    eprintln!();
                }
                "embedded_test_linker_file_not_added_to_rustflags" => {
                    eprintln!();
                    eprintln!(
                        "💡 `embedded-test` not found - make sure `embedded-test.x` is added as a linker script for tests"
                    );
                    eprintln!();
                }
                "free"
                | "malloc"
                | "calloc"
                | "get_free_internal_heap_size"
                | "malloc_internal"
                | "realloc_internal"
                | "calloc_internal"
                | "free_internal" => {
                    eprintln!();
                    eprintln!(
                        "💡 Did you forget the `esp-alloc` dependency or didn't enable the `compat` feature on it?"
                    );
                    eprintln!();
                }
                _ => (),
            },
            // we don't have anything helpful for "missing-lib" yet
            _ => {
                std::process::exit(1);
            }
        }

        std::process::exit(0);
    }

    // The C6 links with `rust-lld` directly. The S3 links through
    // `xtensa-esp32s3-elf-gcc`, which only hands an option on to the linker with
    // `-Wl,` in front. S3 only; delete the `if` together with S3 support.
    let linker_option = if std::env::var_os("CARGO_FEATURE_ESP32S3").is_some() {
        "-Wl,"
    } else {
        ""
    };
    println!(
        "cargo:rustc-link-arg={linker_option}--error-handling-script={}",
        std::env::current_exe().unwrap().display()
    );
}
