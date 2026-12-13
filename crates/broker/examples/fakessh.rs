//! A stand-in for `ssh` in the tests of `vaultwarden-mcp-broker send`: it takes the arguments `send` gives ssh
//! (`-T [ssh args] target remote-bin receive [--days N]`), skips everything up to `receive`, and runs the real
//! broker (`FAKESSH_BIN`) as `receive` on "the other machine" (the data directory `FAKESSH_DATA`). Standard input
//! and output are the pipes of `send`; the standard error reaches the terminal of the sender, like ssh does.

use std::process::{Command, Stdio};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(at) = args.iter().position(|a| a == "receive") else {
        eprintln!("fakessh: no receive in {args:?}");
        std::process::exit(255);
    };
    let bin = std::env::var("FAKESSH_BIN").expect("FAKESSH_BIN");
    let data = std::env::var("FAKESSH_DATA").expect("FAKESSH_DATA");
    let mut cmd = Command::new(bin);
    cmd.args(&args[at..])
        .args(["--data-dir", &data])
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    // the other machine has its own environment: not the terminal of the sender
    cmd.env_remove("VW_MCP_BROKER_ASSUME_TTY");
    for (k, v) in std::env::vars() {
        if let Some(rest) = k.strip_prefix("FAKESSH_ENV_") {
            cmd.env(rest, v);
        }
    }
    let status = cmd.status().expect("run the broker");
    std::process::exit(status.code().unwrap_or(255));
}
