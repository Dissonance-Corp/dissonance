//! The release job's side of the update signature (docs/desktop-code-signing.md):
//!
//!   sign-update keygen <file>
//!       A new key: its private half goes to <file> (which must not exist), its public
//!       half is printed, to add to desktop-native/update-signing-keys.pub.
//!   sign-update public
//!       The public half of the key in DISSONANCE_UPDATE_SIGNING_KEY.
//!   sign-update sign <version> <platform> <kind> <file>
//!       Prints the signature of <file> as that build, made with the key in
//!       DISSONANCE_UPDATE_SIGNING_KEY. Fails when the apps built from this tree would not
//!       take it (the key's public half is not in update-signing-keys.pub).
//!   sign-update verify <version> <platform> <kind> <file> <signature>
//!       Whether the apps built from this tree take <file> with <signature>.
//!
//! The private key is never an argument: arguments show in the list of processes.

use dissonance_release_sig as sig;
use std::path::Path;
use std::process::ExitCode;

const KEY_VAR: &str = "DISSONANCE_UPDATE_SIGNING_KEY";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["keygen", file] => keygen(Path::new(file)),
        ["public"] => private_key().and_then(|key| sig::public_key_of(&key)).map(|public| println!("{public}")),
        ["sign", version, platform, kind, file] => sign(version, platform, kind, Path::new(file)),
        ["verify", version, platform, kind, file, signature] => verify(version, platform, kind, Path::new(file), signature),
        _ => Err("usage: sign-update keygen <file> | public | sign <version> <platform> <kind> <file> | verify <version> <platform> <kind> <file> <signature>".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("sign-update: {why}");
            ExitCode::FAILURE
        }
    }
}

fn private_key() -> Result<String, String> {
    match std::env::var(KEY_VAR) {
        Ok(key) if !key.trim().is_empty() => Ok(key),
        _ => Err(format!("{KEY_VAR} is not set")),
    }
}

fn keygen(file: &Path) -> Result<(), String> {
    use std::io::Write;
    let private = sig::new_private_key()?;
    // Never over a key that is there: losing it means no update can be signed for the
    // apps that trust it.
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    writeln!(out, "{private}").map_err(|e| e.to_string())?;
    println!("{}", sig::public_key_of(&private)?);
    eprintln!("The private key is in {}: store it as the {KEY_VAR} secret and delete the file.", file.display());
    eprintln!("The line above is its public half: add it to desktop-native/update-signing-keys.pub.");
    Ok(())
}

fn sign(version: &str, platform: &str, kind: &str, file: &Path) -> Result<(), String> {
    let (name, size, sha256) = sig::describe_file(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let build = sig::Build { client: sig::CLIENT, version, platform, kind, file_name: &name, size, sha256: &sha256 };
    let signature = sig::sign(&private_key()?, &build)?;
    // Signed with a key the apps don't carry, the release would be one nobody installs.
    sig::verify(&build, &signature).map_err(|e| format!("{name}: {e} (is this key's public half in update-signing-keys.pub?)"))?;
    println!("{signature}");
    Ok(())
}

fn verify(version: &str, platform: &str, kind: &str, file: &Path, signature: &str) -> Result<(), String> {
    let (name, size, sha256) = sig::describe_file(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let build = sig::Build { client: sig::CLIENT, version, platform, kind, file_name: &name, size, sha256: &sha256 };
    sig::verify(&build, signature).map_err(|e| format!("{name}: {e}"))?;
    println!("ok: {name} {version} {platform} {kind}");
    Ok(())
}
