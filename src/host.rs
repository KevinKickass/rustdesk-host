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
    settings.insert("approve-mode".to_owned(), "password".to_owned());
    settings.insert(
        "verification-method".to_owned(),
        "use-permanent-password".to_owned(),
    );
}

fn run_server() -> i32 {
    if !initialize("server") {
        return 1;
    }
    crate::start_server(true, false);
    crate::common::global_clean();
    0
}

fn run_service() -> i32 {
    if !initialize("service") {
        return 1;
    }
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
