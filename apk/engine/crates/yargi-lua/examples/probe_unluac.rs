//! Debug helper: try the generic Rust decompiler on a chunk file.
//! Usage:
//!   cargo run -p yargi-lua --example probe_unluac -- <file> [--original] [--permissive] [--ignore-debug] [--write OUT]

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let path = argv
        .first()
        .expect("usage: <file> [--original] [--permissive] [--ignore-debug] [--write OUT]")
        .clone();
    let mut original = false;
    let mut permissive = false;
    let mut ignore_debug = false;
    let mut write: Option<String> = None;
    let mut inline_high = false;
    let mut index = 1;
    while index < argv.len() {
        match argv[index].as_str() {
            "--original" => original = true,
            "--permissive" => permissive = true,
            "--ignore-debug" => ignore_debug = true,
            "--inline-high" => inline_high = true,
            "--write" => {
                index += 1;
                write = Some(argv.get(index).expect("--write needs a path").clone());
            }
            other => panic!("unknown argument {other}"),
        }
        index += 1;
    }
    let mut data = std::fs::read(&path).expect("read chunk");
    if original {
        data = yargi_core::lua::restore(&data).expect("restore original chunk");
    }
    let mut options = unluac::decompile::DecompileOptions::default();
    if permissive {
        options.generate.mode = unluac::decompile::GenerateMode::Permissive;
    }
    if ignore_debug {
        options.parse.ignore_debug = true;
    }
    if inline_high {
        options.readability = unluac::decompile::ReadabilityOptions {
            return_inline_max_complexity: 1000,
            index_inline_max_complexity: 1000,
            args_inline_max_complexity: 1000,
            access_base_inline_max_complexity: 1000,
        };
    }
    match unluac::decompile::decompile(&data, options) {
        Ok(result) => {
            let generated = result.state.generated.as_ref();
            let kind = generated
                .map(|generated| format!("{:?}", generated.kind))
                .unwrap_or_default();
            let source = generated
                .map(|generated| generated.source.clone())
                .unwrap_or_default();
            if let Some(path) = &write {
                std::fs::write(path, &source).expect("write output");
            }
            let first: String = source.lines().take(6).collect::<Vec<_>>().join("\n");
            println!("OK kind={kind} {} bytes\n{first}", source.len());
        }
        Err(error) => println!("ERR: {error}"),
    }
}
