//! Compile the vendored sqlite-vec 0.1.9 with the SIMD kernels the official
//! wheels use, so vector distances (and their tie order) match Cortex's.

fn main() {
    let dir = "vendor/sqlite-vec";
    println!("cargo:rerun-if-changed={dir}/sqlite-vec.c");
    println!("cargo:rerun-if-changed={dir}/sqlite-vec.h");
    println!("cargo:rerun-if-changed=msvc/sqlite-vec-msvc.c");
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
    // cl.exe needs the GCC alignment attribute spelled its own way; the
    // shim maps it and includes the vendored source unchanged.
    let source = if msvc {
        "msvc/sqlite-vec-msvc.c".to_string()
    } else {
        format!("{dir}/sqlite-vec.c")
    };
    let mut build = cc::Build::new();
    build
        .file(source)
        .include(dir)
        .define("SQLITE_CORE", None)
        .warnings(false);
    match arch.as_str() {
        "aarch64" => {
            // sqlite-vec's int8 NEON kernels pass int8x16_t where uint8x16_t
            // is declared; clang allows it, GCC 14 rejects it without this.
            build
                .define("SQLITE_VEC_ENABLE_NEON", None)
                .flag_if_supported("-flax-vector-conversions");
        }
        "x86_64" => {
            build
                .define("SQLITE_VEC_ENABLE_AVX", None)
                .flag_if_supported("-mavx");
            if msvc {
                build.flag("/arch:AVX");
            }
        }
        _ => {}
    }
    build.compile("sqlite_vec0");
}
