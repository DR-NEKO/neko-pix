use std::{env, fs, path::PathBuf};

fn main() {
    // Bind the curated symbolic icons into both binaries. No runtime resource directory.
    println!("cargo:rerun-if-changed=assets/icons");
    let mut names: Vec<_> = fs::read_dir("assets/icons")
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|s| s.ends_with(".svg"))
        .collect();
    names.sort();
    let mut code = String::from("match path {\n");
    for name in names {
        code.push_str(&format!("{name:?} => Some(&include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/assets/icons/{name}\"))[..]),\n"));
    }
    code.push_str("_ => None }");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icons.rs"),
        code,
    )
    .unwrap();
}
