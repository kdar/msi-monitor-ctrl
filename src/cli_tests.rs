use super::*;

#[test]
fn no_args_launches_gui_mode() {
  let args = Args::try_parse_from(["msi-monitor-ctrl"]).unwrap();
  assert!(!args.is_cli_mode());
  assert!(args.cmd.is_none());
  assert!(args.command.is_none());
}

#[test]
fn cmd_arg_launches_cli_mode() {
  let args = Args::try_parse_from(["msi-monitor-ctrl", "--cmd", "kdar.lua"]).unwrap();
  assert!(args.is_cli_mode());
  assert_eq!(args.cmd.as_deref(), Some("kdar.lua"));
}

#[test]
fn probe_subcommand_parses_json_flag() {
  let args = Args::try_parse_from(["msi-monitor-ctrl", "probe", "--json"]).unwrap();
  assert!(args.is_cli_mode());
  assert_eq!(
    args.command,
    Some(CliCommand::Probe {
      json: true
    })
  );
}
