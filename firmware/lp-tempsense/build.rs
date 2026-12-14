//! Writes the linker script: esp-lp-hal's, but with the top of the RAM kept
//! free for the lp-shared block, and a check that the stack has room.

use std::path::PathBuf;

use lp_shared::address;

/// The least room the stack needs, below the block.
const MIN_STACK: usize = 1024;

fn main() {
    let script = if std::env::var_os("CARGO_FEATURE_ESP32C6").is_some() {
        c6()
    } else {
        s3()
    };
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("lp-tempsense.x"), script).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tlp-tempsense.x");
    println!("cargo:rerun-if-changed=build.rs");
}

/// The C6's LP SRAM starts at 0x5000_0000 for both cores. The first 128
/// bytes are the vector table; the block starts where the RAM ends.
fn c6() -> String {
    let ram = 0x5000_0080;
    format!(
        "ENTRY(reset_vector)

MEMORY
{{
    vector_table(RX) : ORIGIN = 0x50000000, LENGTH = 0x80
    ram(RWX)         : ORIGIN = {ram:#x}, LENGTH = {length:#x}
}}

SECTIONS
{{
    .vector.text :
    {{
        __mtvec_base = .;
        KEEP(*(.init.vector))
        __mtvec_end = .;
    }} > vector_table

    . = ORIGIN(ram);
{SECTIONS}
}}
{STACK}",
        length = address::C6 - ram,
        SECTIONS = SECTIONS,
        STACK = stack(),
    )
}

/// The S3's RTC slow memory starts at 0 for the ULP, with the reset vector.
/// S3 only; delete this function together with S3 support.
fn s3() -> String {
    format!(
        "ENTRY(reset_vector)

MEMORY
{{
    ram(RWX) : ORIGIN = 0, LENGTH = {length:#x}
}}

SECTIONS
{{
    . = ORIGIN(ram);
{SECTIONS}
}}
{STACK}",
        length = address::S3_ULP,
        SECTIONS = SECTIONS,
        STACK = stack(),
    )
}

/// Code and data, as in esp-lp-hal's linker scripts. The reset vector comes
/// first in `.text`.
const SECTIONS: &str = "
    .text ALIGN(4) :
    {
        *(.text.vectors)
        KEEP(*(.init));
        KEEP(*(.init.rust));
        *(.text)
        *(.text*)
    } > ram

    .rodata ALIGN(4) :
    {
        *(.rodata)
        *(.rodata*)
    } > ram

    .data ALIGN(4) :
    {
        *(.data)
        *(.data*)
        *(.sdata)
        *(.sdata*)
    } > ram

    .bss ALIGN(4) :
    {
        *(.bss)
        *(.bss*)
        *(.sbss)
        *(.sbss*)
        PROVIDE(end = .);
    } > ram

    /* Unwinding tables: nothing unwinds on the coprocessor. */
    /DISCARD/ :
    {
        *(.eh_frame)
        *(.eh_frame_hdr)
    }
";

/// The stack grows down from the end of the RAM, right below the block.
fn stack() -> String {
    format!(
        "__stack_top = ORIGIN(ram) + LENGTH(ram);
ASSERT(__stack_top - end >= {MIN_STACK}, \"lp-tempsense: less than {MIN_STACK} bytes left for the stack\");
"
    )
}
