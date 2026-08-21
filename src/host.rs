use crate::ui_cm_interface::{self, Client, ConnectionManager, InvokeUiCM};
use hbb_common::log;

#[derive(Clone, Default)]
struct HeadlessConnectionManager;

impl InvokeUiCM for HeadlessConnectionManager {
    fn add_connection(&self, client: &Client) {
        if client.authorized {
            log::info!(
                "accepted incoming connection {} from {}",
                client.id,
                client.peer_id
            );
        } else {
            log::warn!(
                "rejected unauthenticated incoming connection {} from {}",
                client.id,
                client.peer_id
            );
            ui_cm_interface::close(client.id);
        }
    }

    fn remove_connection(&self, id: i32, _close: bool) {
        log::info!("incoming connection {id} closed");
    }

    fn new_message(&self, id: i32, _text: String) {
        log::debug!("ignored chat message on incoming connection {id}");
    }

    fn change_theme(&self, _dark: String) {}

    fn change_language(&self) {}

    fn show_elevation(&self, _show: bool) {}

    fn update_voice_call_state(&self, client: &Client) {
        if client.incoming_voice_call {
            log::warn!(
                "closed incoming connection {} after unsupported voice-call request",
                client.id
            );
            ui_cm_interface::close(client.id);
        }
    }

    fn file_transfer_log(&self, action: &str, entry: &str) {
        log::info!("file transfer {action}: {entry}");
    }
}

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

fn enforce_host_policy() {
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

fn run_connection_manager() -> i32 {
    if !initialize("cm") {
        return 1;
    }
    #[cfg(target_os = "linux")]
    std::thread::spawn(crate::ipc::start_pa);
    let cm = ConnectionManager {
        ui_handler: HeadlessConnectionManager,
    };
    ui_cm_interface::start_ipc(cm);
    crate::common::global_clean();
    0
}

fn print_help() {
    println!(
        "RustDesk Host {}\n\
         \n\
         Usage: rustdesk-host [COMMAND]\n\
         \n\
         With no command, starts the incoming-only host.\n\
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
        None | Some("--server") => run_server(),
        Some("--service") => run_service(),
        Some("--cm") => run_connection_manager(),
        Some("--help" | "-h") => {
            print_help();
            0
        }
        Some(command) if is_administrative_command(command) => {
            let result = crate::core_main::core_main();
            crate::common::global_clean();
            if result.is_some() {
                eprintln!("Command rejected in host-only mode: {command}");
                2
            } else {
                0
            }
        }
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
