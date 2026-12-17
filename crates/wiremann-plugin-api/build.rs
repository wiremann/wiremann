use std::{env, fs, hash::Hasher, path::PathBuf, process::Command};

const API_VERSION: u32 = 1;
const ABI_REVISION: u32 = 10;
const GPUI_REVISION: &str = "afcb6bf3c73ed5a33077dc8544d7b6db9cb90619";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RUSTC");
    println!("cargo:rerun-if-env-changed=TARGET");
    println!("cargo:rerun-if-env-changed=PROFILE");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_PANIC");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");

    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc)
        .arg("-vV")
        .output()
        .expect("failed to query rustc version for plugin ABI fingerprint");
    assert!(
        output.status.success(),
        "rustc -vV failed while building wiremann-plugin-api"
    );
    let rustc_version = String::from_utf8(output.stdout)
        .expect("rustc -vV output must be UTF-8")
        .trim()
        .to_owned();

    let target = env::var("TARGET").expect("Cargo must provide TARGET");
    let profile = env::var("PROFILE").expect("Cargo must provide PROFILE");
    let gpui_features = if env::var_os("CARGO_FEATURE_GPUI_TEST_SUPPORT").is_some() {
        "default,test-support"
    } else {
        "default"
    };
    let gpui_build_id = format!("gpui-ce@{GPUI_REVISION};features={gpui_features}");
    let mut fingerprint_inputs = vec![
        format!("api-version={API_VERSION}"),
        format!("abi-revision={ABI_REVISION}"),
        format!("package-version={}", env!("CARGO_PKG_VERSION")),
        format!("gpui-build={gpui_build_id}"),
        format!("rustc={rustc_version}"),
        format!("target={target}"),
        format!("profile={profile}"),
        format!("panic={}", env::var("CARGO_CFG_PANIC").unwrap_or_default()),
        format!(
            "rustflags={}",
            env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default()
        ),
    ];

    for (key, value) in env::vars() {
        if key.starts_with("CARGO_CFG_")
            || key.starts_with("CARGO_FEATURE_")
            || key.starts_with("CARGO_PROFILE_")
        {
            fingerprint_inputs.push(format!("{key}={value}"));
            println!("cargo:rerun-if-env-changed={key}");
        }
    }
    fingerprint_inputs.sort_unstable();

    let mut hash = Fnv1a64::new();
    for input in fingerprint_inputs {
        hash.write(input.as_bytes());
        hash.write_u8(0);
    }

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo must provide OUT_DIR"));
    let generated = format!(
        "pub const API_VERSION: u32 = {API_VERSION};\n\
         pub const ABI_REVISION: u32 = {ABI_REVISION};\n\
         pub const GPUI_BUILD_ID: &str = {:?};\n\
         pub const BUILD_HASH: u64 = {:#018x};\n\
         pub const RUSTC_VERSION: &str = {:?};\n\
         pub const TARGET_TRIPLE: &str = {:?};\n",
        gpui_build_id,
        hash.finish(),
        rustc_version,
        target,
    );
    fs::write(out_dir.join("plugin_build_info.rs"), generated)
        .expect("failed to write plugin ABI build information");
}

struct Fnv1a64(u64);

impl Fnv1a64 {
    const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv1a64 {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}
