//! Dump the structure of a (restored) Lua chunk for debugging empty output.
//! Usage: cargo run -p yargi-lua --example dump_chunk -- <file> [--original]

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let path = argv.first().expect("usage: <file> [--original]");
    let original = argv.iter().any(|a| a == "--original");
    let mut data = std::fs::read(path).expect("read");
    if original {
        data = yargi_core::lua::restore(&data).expect("restore");
    }
    let chunk = yargi_lua::chunk::parse_restored(&data).expect("parse");
    let main = &chunk.main;
    println!(
        "main: params={} vararg={} stack={} code={} consts={} protos={} upvals={} total_code={}",
        main.num_params,
        main.is_vararg,
        main.max_stack_size,
        main.code.len(),
        main.constants.len(),
        main.protos.len(),
        main.upvalues.len(),
        main.total_code()
    );
    for (pc, word) in main.code.iter().enumerate() {
        let ins = yargi_lua::decode(*word);
        let mn = ins.opcode.map(|o| o.mnemonic()).unwrap_or("?");
        println!("  [{pc}] {mn}");
    }
    for (i, k) in main.constants.iter().enumerate() {
        println!("  K[{i}] = {k:?}");
    }
    for (i, p) in main.protos.iter().enumerate() {
        println!(
            "  proto[{i}]: params={} code={} consts={} protos={} total={}",
            p.num_params,
            p.code.len(),
            p.constants.len(),
            p.protos.len(),
            p.total_code()
        );
        for (pc, word) in p.code.iter().enumerate() {
            let ins = yargi_lua::decode(*word);
            let mn = ins.opcode.map(|o| o.mnemonic()).unwrap_or("?");
            println!("    [{pc}] {mn}");
        }
    }
}
