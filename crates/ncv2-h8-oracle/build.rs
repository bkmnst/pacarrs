fn main() {
    println!("cargo:rerun-if-changed=vendor/libh8300h");
    println!("cargo:rerun-if-changed=src/bridge.c");
    let big_endian = std::env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("big");
    let endian = if big_endian { "1" } else { "0" };
    cc::Build::new()
        .include("vendor/libh8300h")
        .files([
            "src/bridge.c",
            "vendor/libh8300h/emu.c",
            "vendor/libh8300h/logger.c",
        ])
        .std("c11")
        .define("H8_BIG_ENDIAN", endian)
        .define("H8_REVERSE_BITFIELDS", endian)
        .warnings(false)
        .compile("ncv2_h8300h");
}
