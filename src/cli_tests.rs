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
  let args = Args::try_parse_from(["msi-monitor-ctrl", "--cmd", "script.lua"]).unwrap();
  assert!(args.is_cli_mode());
  assert_eq!(args.cmd.as_deref(), Some("script.lua"));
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

#[test]
fn commands_get_and_set_subcommands_parse() {
  let cmds = Args::try_parse_from(["msi-monitor-ctrl", "commands", "--category", "oled"]).unwrap();
  assert_eq!(
    cmds.command,
    Some(CliCommand::Commands {
      category: Some("oled".into()),
      json: false
    })
  );

  let get = Args::try_parse_from(["msi-monitor-ctrl", "get", "brightness"]).unwrap();
  assert_eq!(
    get.command,
    Some(CliCommand::Get {
      feature: "brightness".into()
    })
  );

  let set = Args::try_parse_from(["msi-monitor-ctrl", "set", "brightness", "80"]).unwrap();
  assert_eq!(
    set.command,
    Some(CliCommand::Set {
      feature: "brightness".into(),
      value: 80
    })
  );
}
