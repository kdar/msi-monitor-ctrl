try {
  autorun();
  // To launch a different program, use autorun("command.exe", ["--with", "--args"]).
} catch (error) {
  console.error(error);
  msgbox("Error", String(error), "error", { Ok: [] });
  exit(1);
}
