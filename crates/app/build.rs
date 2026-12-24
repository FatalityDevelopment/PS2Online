//! Compiles the servers' control channel (`proto/ps2debug.proto`) into gRPC clients, and puts the icon in the program.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The UI runs on the main thread, which Windows gives 1 MiB of stack: a debug build's deep layouts overflow it.
    // 8 MiB, as other GPUI apps use.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    println!("cargo:rerun-if-changed=assets/ps2online.ico");
    embed_resource::compile("assets/ps2online.rc", embed_resource::NONE).manifest_optional()?;
    println!("cargo:rerun-if-changed=../../proto");
    let files = protox::compile(["ps2debug.proto"], ["../../proto"])?;
    tonic_prost_build::configure().build_server(false).compile_fds(files)?;
    Ok(())
}
