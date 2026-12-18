pub(crate) mod relay;
pub(crate) mod update;

fn initialize(log_name: &str) -> bool {
    if !crate::common::global_init() {
        eprintln!("Global initialization failed.");
        return false;
    }
    crate::common::load_custom_client();
    enforce_host_policy();
    hbb_common::init_log(false, log_name);
    true
}

pub(crate) fn enforce_host_policy() {
    hbb_common::config::HARD_SETTINGS
        .write()
        .unwrap()
        .insert("conn-type".to_owned(), "incoming".to_owned());
    let mut settings = hbb_common::config::OVERWRITE_SETTINGS.write().unwrap();
    settings.insert(
        base::config::keys::OPTION_ALLOW_INSECURE_TLS_FALLBACK.to_owned(),
        "N".to_owned(),
    );
    settings.insert("approve-mode".to_owned(), "password".to_owned());
    settings.insert(
        "verification-method".to_owned(),
        "use-permanent-password".to_owned(),
    );
}

pub(crate) fn logo() -> hbb_common::ResultType<String> {
    use image::{
        io::{Limits, Reader},
        ImageFormat,
    };
    use std::{
        fs,
        io::{Cursor, Read},
    };

    let path = std::env::current_exe()?.with_file_name("logo.png");
    if !path.try_exists()? {
        return Ok(crate::ui::get_icon());
    }
    if !fs::metadata(&path)?.is_file() {
        hbb_common::bail!("logo.png is not a regular file");
    }
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        hbb_common::bail!("logo.png exceeds 2 MiB");
    }
    let mut reader = Reader::with_format(Cursor::new(&bytes), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    reader.limits(limits);
    reader.decode()?;
    Ok(format!(
        "data:image/png;base64,{}",
        crate::common::encode64(bytes)
    ))
}

fn run_server() -> i32 {
    if !initialize("server") {
        return 1;
    }
    #[cfg(windows)]
    update::start();
    crate::start_server(true, false);
    crate::common::global_clean();
    0
}

fn run_service() -> i32 {
    if !initialize("service") {
        return 1;
    }
    #[cfg(target_os = "linux")]
    update::start();
    crate::start_os_service();
    crate::common::global_clean();
    0
}

fn run_core(admin_command: Option<&str>) -> i32 {
    use crate::core_main::{core_main, CoreMainAction};

    let status = match core_main() {
        Some(CoreMainAction::StartUi(mut args)) => {
            if let Some(command) = admin_command {
                eprintln!("Command rejected in host-only mode: {command}");
                2
            } else {
                crate::ui::start(&mut args);
                0
            }
        }
        Some(CoreMainAction::ExitFailure(err)) => {
            eprintln!("Command failed: {err}");
            1
        }
        None => 0,
    };
    crate::common::global_clean();
    status
}

fn print_help() {
    println!(
        "RustDesk Host {}\n\
         \n\
         Usage: rustdesk-host [COMMAND]\n\
         \n\
         With no command, opens the incoming-only host window.\n\
         \n\
         Runtime commands:\n\
           --server                 Run the user-session host\n\
           --service                Run the operating-system service\n\
         \n\
         Administrative commands:\n\
           --password PASSWORD      Set the permanent access password\n\
           --get-id                 Print this host's RustDesk ID\n\
           --set-id ID              Change this host's RustDesk ID\n\
           --option KEY [VALUE]     Read or set an option\n\
           --config CONFIG          Configure a self-hosted server\n\
           --version                Print the version\n\
         \n\
         Outgoing remote-control sessions are disabled at compile time.",
        crate::VERSION
    );
}

fn is_administrative_command(command: &str) -> bool {
    matches!(
        command,
        "--version"
            | "--build-date"
            | "--import-config"
            | "--password"
            | "--set-unlock-pin"
            | "--get-id"
            | "--set-id"
            | "--config"
            | "--option"
            | "--assign"
            | "--deploy"
            | "--check-hwcodec-config"
            | "--terminal-helper"
            | "-gtk-sudo"
    )
}

pub fn run() -> i32 {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        None | Some("--cm") => run_core(None),
        Some("--server") => run_server(),
        Some("--service") => run_service(),
        Some("--help" | "-h") => {
            print_help();
            0
        }
        Some(command) if is_administrative_command(command) => run_core(Some(command)),
        Some(command) => {
            eprintln!("Command rejected in host-only mode: {command}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_administrative_command;

    #[test]
    fn outgoing_commands_are_not_administrative_commands() {
        for command in [
            "--connect",
            "--file-transfer",
            "--view-camera",
            "--port-forward",
            "--terminal",
            "--rdp",
            "--play",
        ] {
            assert!(!is_administrative_command(command));
        }
    }
}
