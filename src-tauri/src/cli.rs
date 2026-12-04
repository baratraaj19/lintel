//! The `lintel` command line. The GUI is the default; `--demo` fakes live
//! activities. `scan`, `hook` and `uninstall-hooks` are the scripting surface for
//! the agents module and are filled in at step 3.

pub const HELP: &str = "\
Lintel — a dynamic-island style notch for Windows and macOS

USAGE:
    lintel [--demo]
    lintel scan
    lintel hook <event>
    lintel uninstall-hooks

OPTIONS:
    --demo      Fake live activities so the notch UI can be tried without any
                real integration. Nothing is read from disk and nothing is
                written except your settings.
    --help      Show this text.
    --version   Show the version.

COMMANDS:
    scan               Print the coding-agent sessions found on this machine.
    hook <event>       Receive one Claude Code hook event (used in Precise mode).
    uninstall-hooks    Remove the hooks Lintel added to Claude Code settings.
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Scan,
    Hook { event: String },
    UninstallHooks,
    Help,
    Version,
}

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub demo: bool,
    pub command: Option<Command>,
}

pub fn parse() -> Args {
    let mut args = Args::default();
    let mut rest = std::env::args().skip(1);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--demo" => args.demo = true,
            "--help" | "-h" => args.command = Some(Command::Help),
            "--version" | "-V" => args.command = Some(Command::Version),
            "scan" => args.command = Some(Command::Scan),
            "hook" => {
                args.command = Some(Command::Hook {
                    event: rest.next().unwrap_or_default(),
                })
            }
            "uninstall-hooks" => args.command = Some(Command::UninstallHooks),
            other => {
                eprintln!("lintel: unknown argument '{other}' (see lintel --help)");
                args.command = Some(Command::Help);
            }
        }
    }
    args
}

pub fn run(command: Command) -> i32 {
    match command {
        Command::Help => {
            print_line(HELP);
            0
        }
        Command::Version => {
            print_line(&format!("lintel {}", env!("CARGO_PKG_VERSION")));
            0
        }
        Command::Scan => {
            print_line(
                "lintel scan: the agents module lands in step 3. \
                 Until then this command finds nothing and prints nothing else.",
            );
            2
        }
        Command::Hook { event } => {
            print_line(&format!(
                "lintel hook {event}: precise mode lands in step 8. \
                 No hook is installed and this command did nothing."
            ));
            2
        }
        Command::UninstallHooks => {
            print_line(
                "lintel uninstall-hooks: no hooks are installed, because precise mode \
                 lands in step 8. Claude Code settings were not touched.",
            );
            0
        }
    }
}

/// The GUI builds as a Windows subsystem app, so a terminal command has no stdout.
/// Reattaching to the parent console and writing to `CONOUT$` keeps `lintel scan`
/// usable from a shell.
pub fn console_attach() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn print_line(text: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        if let Ok(mut console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
            let _ = writeln!(console, "{text}");
            return;
        }
    }
    println!("{text}");
}
