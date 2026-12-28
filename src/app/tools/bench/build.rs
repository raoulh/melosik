use std::path::PathBuf;

// Font sizes of the SPEC tokens (px at 720×720) and the scales planned for the square layout
// (480, 720 and 1080 px wide). A size computed at run time outside this list is drawn from the
// nearest embedded size, so every planned scale must be declared here.
const BASE_SIZES: [f32; 7] = [28.0, 32.0, 34.0, 36.0, 80.0, 96.0, 200.0];
const SCALES: [f32; 3] = [480.0 / 720.0, 1.0, 1080.0 / 720.0];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let input = manifest.join("ui/bench.slint");
    println!("cargo:rerun-if-changed=build.rs");

    let sizes: Vec<String> = SCALES
        .iter()
        .flat_map(|scale| {
            BASE_SIZES
                .iter()
                .map(move |size| format!("{}", size * scale))
        })
        .collect();
    // The Slint compiler reads the sizes only from this variable; the build script is
    // single-threaded at this point.
    #[allow(unsafe_code)]
    unsafe {
        std::env::set_var("SLINT_FONT_SIZES", sizes.join(","));
    }

    let variants = [
        (
            "embedded.rs",
            slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer,
        ),
        // The font file is embedded as is and rasterized at run time by the renderer.
        ("sysfonts.rs", slint_build::EmbedResourcesKind::EmbedFiles),
    ];
    for (file, kind) in variants {
        let config = slint_build::CompilerConfiguration::new()
            .with_edition((1, 19))
            .embed_resources(kind);
        let deps = slint_build::compile_with_output_path(&input, out.join(file), config)?;
        for dep in deps {
            println!("cargo:rerun-if-changed={}", dep.display());
        }
    }
    Ok(())
}
