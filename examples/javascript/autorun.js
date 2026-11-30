import ctrl from "ctrl:v2";

try {
  ctrl.app.autorun();
  // To launch a different program, use ctrl.app.autorun("command.exe", ["--with", "--args"]).
} catch (error) {
  console.error(error);
  ctrl.app.alert("Error", String(error), "error");
  ctrl.app.exit(1);
}
