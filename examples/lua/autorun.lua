local ctrl = require("ctrl:v2")

local function error_handler(err)
  print("ERROR:", err)
  ctrl.app.alert("Error", tostring(err), "error")
  ctrl.app.exit(1)
end

xpcall(ctrl.app.autorun, error_handler)

-- Or launch a specific executable with arguments:
-- xpcall(ctrl.app.autorun, error_handler, "command.exe", { "--with", "--args" })
