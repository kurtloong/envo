//! Value-free operations on a project's materialized dotenv files.
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

fn keys(path: &Path) -> io::Result<BTreeSet<String>> {
    let text = fs::read_to_string(path)?;
    Ok(envo_dotenv::parse_dotenv_to_payload(&text)
        .entries
        .into_iter()
        .map(|entry| entry.key)
        .collect())
}

fn run(args: &[OsString], out: &mut impl Write) -> io::Result<()> {
    match args {
        [op, file] if op == "keys" => {
            for key in keys(file.as_ref())? {
                writeln!(out, "{key}")?;
            }
        }
        [op, example, file] if op == "missing" => {
            let required = keys(example.as_ref())?;
            let present = keys(file.as_ref())?;
            for key in required.difference(&present) {
                writeln!(out, "{key}")?;
            }
        }
        [op, file, destination] if op == "template" => {
            let names = keys(file.as_ref())?;
            let path = Path::new(destination);
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            for key in names {
                writeln!(temp, "{key}=")?;
            }
            temp.persist_noclobber(path)?;
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Usage: envo-env keys FILE | missing EXAMPLE FILE | template FILE NEW_EXAMPLE",
            ))
        }
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run(
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
        &mut io::stdout().lock(),
    ) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_only_handles_quoted_lines_and_template_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".env").into_os_string();
        let example = dir.path().join(".env.example").into_os_string();
        fs::write(
            &file,
            "# private note\nexport B=\"secret\nINNER=hidden\"\nA=\nB=last\n",
        )
        .unwrap();
        let mut out = Vec::new();
        run(&["keys".into(), file.clone()], &mut out).unwrap();
        assert_eq!(out, b"A\nB\n");
        run(
            &["template".into(), file.clone(), example.clone()],
            &mut out,
        )
        .unwrap();
        assert_eq!(fs::read(&example).unwrap(), b"A=\nB=\n");
        fs::write(&example, "C=keep\nB=\n").unwrap();
        assert!(run(
            &["template".into(), file.clone(), example.clone()],
            &mut out
        )
        .is_err());
        out.clear();
        run(&["missing".into(), example.clone(), file], &mut out).unwrap();
        assert_eq!(out, b"C\n");
        assert_eq!(fs::read(&example).unwrap(), b"C=keep\nB=\n");
    }
}
