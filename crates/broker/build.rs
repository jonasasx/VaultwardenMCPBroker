//! Embeds the icon and version information into vaultwarden-mcp-broker.exe (Windows only).
//! The icon is drawn by `assets/icon/make_icon.py`; change it there and rebuild.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon/icon.ico");
        res.set_language(0x0409); // English (United States)
        res.set("ProductName", "Vaultwarden MCP Broker");
        res.set(
            "FileDescription",
            "Vaultwarden MCP Broker: AI agents use passwords from the vault without seeing them",
        );
        res.set("CompanyName", "vaultwarden-mcp-broker contributors");
        res.set("LegalCopyright", "Copyright (c) 2026 Ivan Volynkin");
        res.set("OriginalFilename", "vaultwarden-mcp-broker.exe");
        res.set("InternalName", "vaultwarden-mcp-broker");
        res.set("ProductVersion", &version);
        res.set("FileVersion", &version);
        if let Err(err) = res.compile() {
            // the icon is cosmetic: report it, but do not fail a build on a machine without the resource compiler
            println!("cargo:warning=could not embed the icon and version information: {err}");
        }
    }
}
