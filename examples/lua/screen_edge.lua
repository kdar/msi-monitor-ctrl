local ctrl = require("ctrl:v2")

---@type PluginV2
local M = {}

local edge_id

-- `ev.edge` is one of: "n", "s", "w", "e", "ne", "nw", "se", "sw".
-- Fires once when the mouse enters an edge/corner; it does not repeat
-- while the mouse stays in the same zone.
function M.init()
  edge_id = ctrl.events.screen_edge()
end

function M.on_screen_edge(ev)
  if ev.id == edge_id and ev.edge == "e" and ctrl.monitor.is_connected() then
    ctrl.monitor.open():set_kvm(2)
  end
end

return M
